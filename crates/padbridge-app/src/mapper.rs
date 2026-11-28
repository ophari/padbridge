use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use padbridge_core::calibration::DeviceCalibration;
use padbridge_core::config::find_matching_profile_with_warnings;
use padbridge_core::mapping::{MappingProfile, map_input};
use padbridge_core::state::{DeviceInfo, DeviceStatus, RawInputState};
use padbridge_ffi::{SharedXInputMemory, current_process_id, tick_count_ms};
use padbridge_input::{DirectInputManager, PollRate};
use padbridge_xinput::XInputGamepad;
use padbridge_xinput::shm::{HEARTBEAT_STALE_MS, SHARED_MEMORY_NAME, SHARED_SLOT_COUNT};

use crate::logger;

#[allow(dead_code)]
#[derive(Clone, Debug, Default)]
pub struct MapperSlotTelemetry {
    pub slot_index: usize,
    pub device_name: String,
    pub connected: bool,
    pub packet_number: u32,
    pub rumble_left: u16,
    pub rumble_right: u16,
    pub proxy_active: bool,
}

#[derive(Clone, Debug)]
pub struct MapperTelemetry {
    pub running: bool,
    pub poll_hz: u16,
    pub active_slots: usize,
    pub slots: [MapperSlotTelemetry; SHARED_SLOT_COUNT],
    pub last_event: String,
}

impl Default for MapperTelemetry {
    fn default() -> Self {
        Self {
            running: false,
            poll_hz: 250,
            active_slots: 0,
            slots: std::array::from_fn(|idx| MapperSlotTelemetry {
                slot_index: idx,
                ..Default::default()
            }),
            last_event: String::new(),
        }
    }
}

type CalibrateRequest = (usize, mpsc::SyncSender<Option<DeviceCalibration>>);

struct SharedMapperState {
    poll_rate: PollRate,
    override_profile: Option<MappingProfile>,
    telemetry: MapperTelemetry,
    devices: Vec<DeviceInfo>,
    raw_states: Vec<RawInputState>,
    force_refresh: bool,
    calibrate_req: Option<CalibrateRequest>,
}

pub struct MapperService {
    stop_flag: Arc<AtomicBool>,
    alive_flag: Arc<AtomicBool>,
    shared: Arc<Mutex<SharedMapperState>>,
    thread: Option<JoinHandle<()>>,
}

impl MapperService {
    pub fn start(
        profiles_dir: PathBuf,
        poll_rate: PollRate,
        override_profile: Option<MappingProfile>,
    ) -> Result<Self, String> {
        Self::start_with_shm_name(
            SHARED_MEMORY_NAME.to_string(),
            profiles_dir,
            poll_rate,
            override_profile,
        )
    }

    pub(crate) fn start_with_shm_name(
        shm_name: String,
        profiles_dir: PathBuf,
        poll_rate: PollRate,
        override_profile: Option<MappingProfile>,
    ) -> Result<Self, String> {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let alive_flag = Arc::new(AtomicBool::new(true));
        let shared = Arc::new(Mutex::new(SharedMapperState {
            poll_rate,
            override_profile,
            telemetry: MapperTelemetry {
                running: true,
                poll_hz: poll_rate.hz(),
                ..Default::default()
            },
            devices: Vec::new(),
            raw_states: Vec::new(),
            force_refresh: false,
            calibrate_req: None,
        }));

        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let stop_bg = Arc::clone(&stop_flag);
        let alive_bg = Arc::clone(&alive_flag);
        let shared_bg = Arc::clone(&shared);

        let handle = thread::Builder::new()
            .name("padbridge-mapper".to_string())
            .spawn(move || {
                run_mapper_loop(
                    shm_name,
                    profiles_dir,
                    stop_bg,
                    alive_bg,
                    shared_bg,
                    ready_tx,
                );
            })
            .map_err(|e| format!("Failed to spawn mapper thread: {e}"))?;

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                stop_flag,
                alive_flag,
                shared,
                thread: Some(handle),
            }),
            Ok(Err(err)) => {
                let _ = handle.join();
                Err(err)
            }
            Err(_) => {
                let _ = handle.join();
                Err("Mapper thread exited before initialization".to_string())
            }
        }
    }

    pub fn is_running(&self) -> bool {
        self.alive_flag.load(Ordering::Acquire)
    }

    pub fn update_poll_rate(&self, rate: PollRate) {
        if let Ok(mut guard) = self.shared.lock() {
            guard.poll_rate = rate;
            guard.telemetry.poll_hz = rate.hz();
        }
    }

    pub fn update_profile(&self, profile: MappingProfile) {
        if let Ok(mut guard) = self.shared.lock() {
            guard.override_profile = Some(profile);
        }
    }

    pub fn request_refresh(&self) {
        if let Ok(mut guard) = self.shared.lock() {
            guard.force_refresh = true;
        }
    }

    pub fn calibrate_center(&self, device_index: usize) -> Option<DeviceCalibration> {
        let (tx, rx) = mpsc::sync_channel(1);
        if let Ok(mut guard) = self.shared.lock() {
            guard.calibrate_req = Some((device_index, tx));
        } else {
            return None;
        }
        rx.recv_timeout(Duration::from_millis(500)).ok().flatten()
    }

    pub fn devices(&self) -> Vec<DeviceInfo> {
        match self.shared.lock() {
            Ok(guard) => guard.devices.clone(),
            Err(_) => Vec::new(),
        }
    }

    pub fn raw_state(&self, device_index: usize) -> RawInputState {
        match self.shared.lock() {
            Ok(guard) => guard
                .raw_states
                .get(device_index)
                .cloned()
                .unwrap_or_default(),
            Err(_) => RawInputState::default(),
        }
    }

    pub fn telemetry(&self) -> MapperTelemetry {
        match self.shared.lock() {
            Ok(guard) => guard.telemetry.clone(),
            Err(_) => MapperTelemetry::default(),
        }
    }

    pub fn stop(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
        self.alive_flag.store(false, Ordering::Release);
    }
}

impl Drop for MapperService {
    fn drop(&mut self) {
        self.stop_inner();
    }
}

pub fn request_stop_external() -> Result<bool, String> {
    let Ok(shm) = SharedXInputMemory::open_existing(SHARED_MEMORY_NAME) else {
        return Ok(false);
    };
    let active = shm.layout().is_mapper_active(tick_count_ms());
    shm.layout().request_stop();
    Ok(active)
}

fn resolve_slot_profile(
    profiles_dir: &Path,
    dev: &DeviceInfo,
    override_profile: Option<&MappingProfile>,
) -> MappingProfile {
    if let Some(ovr) = override_profile {
        let same_guid = !dev.guid.is_empty()
            && !ovr.device_guid.is_empty()
            && ovr.device_guid.eq_ignore_ascii_case(&dev.guid);
        let same_vid_pid = dev.vid != 0 && ovr.device_vid == dev.vid && ovr.device_pid == dev.pid;
        let generic_unscoped =
            ovr.device_vid == 0 && ovr.device_pid == 0 && ovr.device_guid.is_empty();
        if same_guid || same_vid_pid || generic_unscoped {
            return ovr.clone();
        }
    }

    let scan = find_matching_profile_with_warnings(profiles_dir, dev);
    for warn in &scan.warnings {
        logger::log_warn(&format!("Mapper skipped corrupt profile: {warn}"));
    }
    if let Some((_, loaded)) = scan.matched {
        return loaded;
    }

    MappingProfile::for_device(dev)
}

fn assign_devices_to_slots(
    devices: &[DeviceInfo],
    slot_guids: &mut [Option<String>; SHARED_SLOT_COUNT],
) -> [Option<usize>; SHARED_SLOT_COUNT] {
    let mut assignments = [None; SHARED_SLOT_COUNT];
    let mut used_devices = vec![false; devices.len()];

    // Pass 1: preserve existing slot assignments by GUID (supports seamless UC-4 reconnect).
    for (slot_idx, slot_guid) in slot_guids.iter().enumerate() {
        if let Some(guid) = slot_guid
            && let Some((dev_idx, dev)) = devices
                .iter()
                .enumerate()
                .find(|(_, d)| d.guid.eq_ignore_ascii_case(guid))
        {
            used_devices[dev_idx] = true;
            if dev.status == DeviceStatus::Connected {
                assignments[slot_idx] = Some(dev_idx);
            }
        }
    }

    // Pass 2: assign newly attached devices into empty slots first, then previously disconnected slots.
    for (dev_idx, dev) in devices.iter().enumerate() {
        if used_devices[dev_idx] || dev.status != DeviceStatus::Connected {
            continue;
        }
        if let Some(empty_slot) = slot_guids.iter().position(Option::is_none) {
            slot_guids[empty_slot] = Some(dev.guid.clone());
            assignments[empty_slot] = Some(dev_idx);
        } else if let Some(free_slot) = assignments.iter().position(Option::is_none) {
            slot_guids[free_slot] = Some(dev.guid.clone());
            assignments[free_slot] = Some(dev_idx);
        }
    }

    assignments
}

fn run_mapper_loop(
    shm_name: String,
    profiles_dir: PathBuf,
    stop_flag: Arc<AtomicBool>,
    alive_flag: Arc<AtomicBool>,
    shared: Arc<Mutex<SharedMapperState>>,
    ready_tx: mpsc::Sender<Result<(), String>>,
) {
    let shm = match SharedXInputMemory::create_or_open(&shm_name) {
        Ok(mem) => mem,
        Err(err) => {
            alive_flag.store(false, Ordering::Release);
            let _ = ready_tx.send(Err(err));
            return;
        }
    };

    let mut mgr = DirectInputManager::new();
    if let Err(err) = mgr.refresh_devices(None) {
        logger::log_warn(&format!("Mapper initial device refresh failed: {err}"));
    }
    let initial_devices = mgr.devices();
    if let Ok(mut guard) = shared.lock() {
        guard.raw_states = vec![RawInputState::default(); initial_devices.len()];
        guard.devices = initial_devices.clone();
    }
    shm.layout()
        .init_mapper(current_process_id(), tick_count_ms());

    let _ = ready_tx.send(Ok(()));

    let mut slot_guids: [Option<String>; SHARED_SLOT_COUNT] = [None, None, None, None];
    let mut last_rumble_seq = [0_u32; SHARED_SLOT_COUNT];
    let mut last_refresh = Instant::now();
    let mut cached_devices = initial_devices;
    let mut cached_assignments = assign_devices_to_slots(&cached_devices, &mut slot_guids);
    let mut last_override: Option<MappingProfile> = None;
    let mut cached_profiles: Vec<MappingProfile> = cached_devices
        .iter()
        .map(|d| resolve_slot_profile(&profiles_dir, d, None))
        .collect();

    while !stop_flag.load(Ordering::Acquire) && shm.layout().is_mapper_enabled() {
        let (poll_rate, mut override_profile, force_refresh, cal_req) = match shared.lock() {
            Ok(mut guard) => {
                let fr = guard.force_refresh;
                guard.force_refresh = false;
                let cr = guard.calibrate_req.take();
                (guard.poll_rate, guard.override_profile.clone(), fr, cr)
            }
            Err(_) => break,
        };

        let mut recompute_profiles = override_profile != last_override;
        if force_refresh || last_refresh.elapsed() >= Duration::from_secs(2) {
            if let Err(err) = mgr.refresh_devices(None) {
                logger::log_warn(&format!("Mapper periodic device refresh failed: {err}"));
            }
            cached_devices = mgr.devices();
            cached_assignments = assign_devices_to_slots(&cached_devices, &mut slot_guids);
            last_refresh = Instant::now();
            recompute_profiles = true;
        }

        if let Some((dev_idx, reply_tx)) = cal_req {
            let _ = mgr.poll_device(dev_idx, None);
            let res = if mgr.calibrate_center(dev_idx) {
                let cal = mgr.calibration(dev_idx);
                if let (Some(c), Some(ovr)) = (cal, override_profile.as_mut()) {
                    ovr.calibration = c;
                }
                cal
            } else {
                None
            };
            recompute_profiles = true;
            let _ = reply_tx.send(res);
        }

        if recompute_profiles {
            cached_profiles = cached_devices
                .iter()
                .map(|d| resolve_slot_profile(&profiles_dir, d, override_profile.as_ref()))
                .collect();
            for (dev_idx, prof) in cached_profiles.iter().enumerate() {
                mgr.set_calibration(dev_idx, prof.calibration);
            }
            last_override = override_profile.clone();
        }

        let now_ms = tick_count_ms();
        let mut active_slots = 0usize;
        let mut next_slots: [MapperSlotTelemetry; SHARED_SLOT_COUNT] =
            std::array::from_fn(|idx| MapperSlotTelemetry {
                slot_index: idx,
                ..Default::default()
            });
        let mut new_event: Option<String> = None;
        let mut latest_raws = vec![RawInputState::default(); cached_devices.len()];

        for (dev_idx, dev) in cached_devices.iter().enumerate() {
            if dev.status == DeviceStatus::Connected {
                latest_raws[dev_idx] = mgr.poll_device(dev_idx, None);
            }
        }

        for slot_idx in 0..SHARED_SLOT_COUNT {
            let mut slot_tel = MapperSlotTelemetry {
                slot_index: slot_idx,
                ..Default::default()
            };
            let proxy_hb = shm.layout().proxy_heartbeat_ms(slot_idx);
            slot_tel.proxy_active =
                proxy_hb != 0 && now_ms.saturating_sub(proxy_hb) <= HEARTBEAT_STALE_MS;

            if let Some(dev_idx) = cached_assignments[slot_idx]
                && let Some(dev) = cached_devices.get(dev_idx)
                && dev.status == DeviceStatus::Connected
                && let Some(profile) = cached_profiles.get(dev_idx)
            {
                let raw = &latest_raws[dev_idx];
                let mapped = map_input(raw, profile);
                let xi = XInputGamepad::from(&mapped);
                let pkt =
                    shm.layout()
                        .write_slot_state(slot_idx, true, dev.supports_ff, xi, now_ms);

                active_slots += 1;
                slot_tel.device_name = dev.name.clone();
                slot_tel.connected = true;
                slot_tel.packet_number = pkt;
            } else {
                shm.layout().write_slot_state(
                    slot_idx,
                    false,
                    false,
                    XInputGamepad::default(),
                    now_ms,
                );
            }

            let rumble = shm.layout().read_rumble(slot_idx);
            slot_tel.rumble_left = rumble.left;
            slot_tel.rumble_right = rumble.right;
            if rumble.seq != last_rumble_seq[slot_idx] {
                last_rumble_seq[slot_idx] = rumble.seq;
                let ff_dispatched = if let Some(dev_idx) = cached_assignments[slot_idx] {
                    mgr.set_rumble(dev_idx, rumble.left, rumble.right)
                } else {
                    false
                };
                new_event = Some(format!(
                    "Slot {} rumble L:{} R:{} ({})",
                    slot_idx + 1,
                    rumble.left,
                    rumble.right,
                    if ff_dispatched {
                        "FF dispatched"
                    } else {
                        "no FF hardware"
                    }
                ));
            }

            next_slots[slot_idx] = slot_tel;
        }

        shm.layout().touch_heartbeat(now_ms);

        if let Ok(mut guard) = shared.lock() {
            guard.telemetry.running = true;
            guard.telemetry.poll_hz = poll_rate.hz();
            guard.telemetry.active_slots = active_slots;
            guard.telemetry.slots = next_slots;
            guard.devices = cached_devices.clone();
            guard.raw_states = latest_raws;
            if let Some(ev) = new_event {
                guard.telemetry.last_event = ev;
            }
        }

        thread::sleep(poll_rate.interval());
    }

    shm.layout().stop_mapper();
    if let Ok(mut guard) = shared.lock() {
        guard.telemetry.running = false;
        guard.telemetry.active_slots = 0;
    }
    alive_flag.store(false, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use padbridge_xinput::XInputVibration;

    use super::*;

    // DirectInput8 per-process HID device handles must not be opened concurrently across
    // parallel test threads in the same test runner process.
    static DINPUT_TEST_MUTEX: Mutex<()> = Mutex::new(());

    #[test]
    fn mapper_service_publishes_state_and_receives_rumble_over_shm() {
        let _lock = DINPUT_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let shm_name = format!("Local\\PadBridgeMapperTest_{}", current_process_id());
        let service = MapperService::start_with_shm_name(
            shm_name.clone(),
            PathBuf::from("profiles"),
            PollRate::Hz250,
            None,
        )
        .expect("MapperService should start");

        thread::sleep(Duration::from_millis(60));
        assert!(service.is_running());

        let reader =
            SharedXInputMemory::open_existing(&shm_name).expect("open mapper shared memory");
        assert!(reader.layout().is_mapper_active(tick_count_ms()));

        reader.layout().write_rumble(
            0,
            XInputVibration {
                w_left_motor_speed: 33_000,
                w_right_motor_speed: 11_000,
            },
            tick_count_ms(),
        );

        let mut tel = service.telemetry();
        for _ in 0..30 {
            if tel.slots[0].rumble_left == 33_000 {
                break;
            }
            thread::sleep(Duration::from_millis(15));
            tel = service.telemetry();
        }
        assert!(tel.running);
        assert_eq!(tel.poll_hz, 250);
        assert_eq!(tel.slots[0].rumble_left, 33_000);
        assert_eq!(tel.slots[0].rumble_right, 11_000);

        service.stop();
        assert!(!reader.layout().is_mapper_active(tick_count_ms()));
    }

    #[test]
    fn measure_input_to_shared_memory_p95_latency_and_dual_slots() {
        let _lock = DINPUT_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let shm_name = format!("Local\\PadBridgeNfr1Test_{}", current_process_id());
        let shm = SharedXInputMemory::create_or_open(&shm_name).expect("create shm");
        let mut mgr = DirectInputManager::new();
        let summary = mgr.refresh_devices(None).expect("refresh");
        shm.layout()
            .init_mapper(current_process_id(), tick_count_ms());

        let profile = MappingProfile::default_generic();
        let mut latencies_us = Vec::with_capacity(250);
        for _ in 0..250 {
            let t0 = Instant::now();
            let now = tick_count_ms();
            let raw = mgr.poll_device(0, None);
            let mapped = map_input(&raw, &profile);
            let xi = XInputGamepad::from(&mapped);
            shm.layout()
                .write_slot_state(0, summary.total_connected > 0, false, xi, now);
            if summary.total_connected >= 2 {
                let raw2 = mgr.poll_device(1, None);
                let mapped2 = map_input(&raw2, &profile);
                shm.layout()
                    .write_slot_state(1, true, false, XInputGamepad::from(&mapped2), now);
            }
            let _ = shm.layout().read_slot_state(0, now);
            latencies_us.push(t0.elapsed().as_micros() as u64);
        }

        latencies_us.sort_unstable();
        let p50 = latencies_us[latencies_us.len() / 2];
        let p95 = latencies_us[(latencies_us.len() * 95) / 100];
        let max = *latencies_us.last().unwrap_or(&0);
        println!(
            "NFR-1 pipeline latency (250 samples, devices={}): p50={}us p95={}us max={}us",
            summary.total_connected, p50, p95, max
        );
        // NFR-1 target: p95 < 5 ms (5000 us)
        assert!(p95 < 5_000, "NFR-1 p95 latency exceeded 5ms: {p95}us");
        shm.layout().stop_mapper();
    }
}
