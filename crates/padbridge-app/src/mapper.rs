use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use padbridge_core::calibration::DeviceCalibration;
use padbridge_core::config::{ConfigError, find_matching_profile_with_warnings};
use padbridge_core::mapping::{MappingProfile, map_input};
use padbridge_core::state::{DeviceInfo, DeviceStatus, RawInputState};
use padbridge_ffi::{
    HighResSleeper, SharedXInputMemory, boost_current_thread_priority, current_process_id,
    tick_count_ms,
};
use padbridge_input::{DirectInputManager, PollRate};
use padbridge_xinput::XInputGamepad;
use padbridge_xinput::shm::{
    HEARTBEAT_STALE_MS, SHARED_MEMORY_NAME, SHARED_SLOT_COUNT, SharedMemoryLayout,
};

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

pub(crate) struct ResolvedProfile {
    pub profile: MappingProfile,
    pub path: Option<PathBuf>,
    pub warnings: Vec<ConfigError>,
}

pub(crate) fn resolve_profile_for_device(
    profiles_dir: &Path,
    dev: &DeviceInfo,
    override_profile: Option<&MappingProfile>,
) -> ResolvedProfile {
    if let Some(ovr) = override_profile {
        let same_guid = !dev.guid.is_empty()
            && !ovr.device_guid.is_empty()
            && ovr.device_guid.eq_ignore_ascii_case(&dev.guid);
        let same_vid_pid = dev.vid != 0 && ovr.device_vid == dev.vid && ovr.device_pid == dev.pid;
        let generic_unscoped =
            ovr.device_vid == 0 && ovr.device_pid == 0 && ovr.device_guid.is_empty();
        if same_guid || same_vid_pid || generic_unscoped {
            return ResolvedProfile {
                profile: ovr.clone(),
                path: None,
                warnings: Vec::new(),
            };
        }
    }

    let scan = find_matching_profile_with_warnings(profiles_dir, dev);
    for warn in &scan.warnings {
        logger::log_warn(&format!("Skipped corrupt profile: {warn}"));
    }
    if let Some((path, loaded)) = scan.matched {
        return ResolvedProfile {
            profile: loaded,
            path: Some(path),
            warnings: scan.warnings,
        };
    }

    ResolvedProfile {
        profile: MappingProfile::for_device(dev),
        path: None,
        warnings: scan.warnings,
    }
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

struct MapperLoopState {
    slot_guids: [Option<String>; SHARED_SLOT_COUNT],
    last_rumble_seq: [u32; SHARED_SLOT_COUNT],
    last_refresh: Instant,
    cached_devices: Vec<DeviceInfo>,
    cached_assignments: [Option<usize>; SHARED_SLOT_COUNT],
    last_override: Option<MappingProfile>,
    cached_profiles: Vec<MappingProfile>,
}

struct LoopCommands {
    poll_rate: PollRate,
    override_profile: Option<MappingProfile>,
    force_refresh: bool,
    cal_req: Option<CalibrateRequest>,
}

struct PollBatchOutput {
    active_slots: usize,
    next_slots: [MapperSlotTelemetry; SHARED_SLOT_COUNT],
    latest_raws: Vec<RawInputState>,
    new_event: Option<String>,
}

fn take_loop_commands(shared: &Mutex<SharedMapperState>) -> Option<LoopCommands> {
    let mut guard = shared.lock().ok()?;
    let force_refresh = guard.force_refresh;
    guard.force_refresh = false;
    let cal_req = guard.calibrate_req.take();
    Some(LoopCommands {
        poll_rate: guard.poll_rate,
        override_profile: guard.override_profile.clone(),
        force_refresh,
        cal_req,
    })
}

fn handle_calibration_request(
    mgr: &mut DirectInputManager,
    cal_req: CalibrateRequest,
    override_profile: &mut Option<MappingProfile>,
) {
    let (dev_idx, reply_tx) = cal_req;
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
    let _ = reply_tx.send(res);
}

fn rebuild_cached_profiles(
    mgr: &mut DirectInputManager,
    profiles_dir: &Path,
    state: &mut MapperLoopState,
    override_profile: Option<&MappingProfile>,
) {
    state.cached_profiles = state
        .cached_devices
        .iter()
        .map(|d| resolve_profile_for_device(profiles_dir, d, override_profile).profile)
        .collect();
    for (dev_idx, prof) in state.cached_profiles.iter().enumerate() {
        if prof.calibration != DeviceCalibration::default() {
            mgr.set_calibration(dev_idx, prof.calibration);
        }
    }
    state.last_override = override_profile.cloned();
}

fn poll_connected_devices(
    mgr: &mut DirectInputManager,
    devices: &[DeviceInfo],
) -> Vec<RawInputState> {
    let mut latest_raws = vec![RawInputState::default(); devices.len()];
    for (dev_idx, dev) in devices.iter().enumerate() {
        if dev.status == DeviceStatus::Connected {
            latest_raws[dev_idx] = mgr.poll_device(dev_idx, None);
        }
    }
    latest_raws
}

fn publish_slot_and_rumble(
    mgr: &mut DirectInputManager,
    layout: &SharedMemoryLayout,
    state: &mut MapperLoopState,
    latest_raws: &[RawInputState],
    slot_idx: usize,
    now_ms: u64,
) -> (MapperSlotTelemetry, bool, Option<String>) {
    let mut slot_tel = MapperSlotTelemetry {
        slot_index: slot_idx,
        ..Default::default()
    };
    let proxy_hb = layout.proxy_heartbeat_ms(slot_idx);
    slot_tel.proxy_active = proxy_hb != 0 && now_ms.saturating_sub(proxy_hb) <= HEARTBEAT_STALE_MS;

    let mut is_active = false;
    if let Some(dev_idx) = state.cached_assignments[slot_idx]
        && let Some(dev) = state.cached_devices.get(dev_idx)
        && dev.status == DeviceStatus::Connected
        && let Some(profile) = state.cached_profiles.get(dev_idx)
    {
        let mapped = map_input(&latest_raws[dev_idx], profile);
        let pkt = layout.write_slot_state(
            slot_idx,
            true,
            dev.supports_ff,
            XInputGamepad::from(&mapped),
            now_ms,
        );
        is_active = true;
        slot_tel.device_name = dev.name.clone();
        slot_tel.connected = true;
        slot_tel.packet_number = pkt;
    } else {
        layout.write_slot_state(slot_idx, false, false, XInputGamepad::default(), now_ms);
    }

    let rumble = layout.read_rumble(slot_idx);
    slot_tel.rumble_left = rumble.left;
    slot_tel.rumble_right = rumble.right;
    let mut event = None;
    if rumble.seq != state.last_rumble_seq[slot_idx] {
        state.last_rumble_seq[slot_idx] = rumble.seq;
        let ff_dispatched = state.cached_assignments[slot_idx]
            .is_some_and(|dev_idx| mgr.set_rumble(dev_idx, rumble.left, rumble.right));
        event = Some(format!(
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

    (slot_tel, is_active, event)
}

fn poll_and_publish_slots(
    mgr: &mut DirectInputManager,
    layout: &SharedMemoryLayout,
    state: &mut MapperLoopState,
    now_ms: u64,
) -> PollBatchOutput {
    let latest_raws = poll_connected_devices(mgr, &state.cached_devices);
    let mut active_slots = 0usize;
    let mut new_event = None;
    let mut next_slots: [MapperSlotTelemetry; SHARED_SLOT_COUNT] =
        std::array::from_fn(|idx| MapperSlotTelemetry {
            slot_index: idx,
            ..Default::default()
        });

    for (slot_idx, slot_out) in next_slots.iter_mut().enumerate() {
        let (slot_tel, is_active, event) =
            publish_slot_and_rumble(mgr, layout, state, &latest_raws, slot_idx, now_ms);
        if is_active {
            active_slots += 1;
        }
        if event.is_some() {
            new_event = event;
        }
        *slot_out = slot_tel;
    }

    layout.touch_heartbeat(now_ms);
    PollBatchOutput {
        active_slots,
        next_slots,
        latest_raws,
        new_event,
    }
}

fn sync_shared_telemetry(
    shared: &Mutex<SharedMapperState>,
    poll_rate: PollRate,
    devices: &[DeviceInfo],
    batch: PollBatchOutput,
) {
    if let Ok(mut guard) = shared.lock() {
        guard.telemetry.running = true;
        guard.telemetry.poll_hz = poll_rate.hz();
        guard.telemetry.active_slots = batch.active_slots;
        guard.telemetry.slots = batch.next_slots;
        guard.devices = devices.to_vec();
        guard.raw_states = batch.latest_raws;
        if let Some(ev) = batch.new_event {
            guard.telemetry.last_event = ev;
        }
    }
}

fn init_mapper_loop_state(
    mgr: &mut DirectInputManager,
    profiles_dir: &Path,
    shared: &Mutex<SharedMapperState>,
) -> MapperLoopState {
    if let Err(err) = mgr.refresh_devices(None) {
        logger::log_warn(&format!("Mapper initial device refresh failed: {err}"));
    }
    let initial_devices = mgr.devices();
    if let Ok(mut guard) = shared.lock() {
        guard.raw_states = vec![RawInputState::default(); initial_devices.len()];
        guard.devices = initial_devices.clone();
    }
    let mut slot_guids: [Option<String>; SHARED_SLOT_COUNT] = [None, None, None, None];
    let cached_assignments = assign_devices_to_slots(&initial_devices, &mut slot_guids);
    let cached_profiles = initial_devices
        .iter()
        .map(|d| resolve_profile_for_device(profiles_dir, d, None).profile)
        .collect();
    MapperLoopState {
        slot_guids,
        last_rumble_seq: [0_u32; SHARED_SLOT_COUNT],
        last_refresh: Instant::now(),
        cached_devices: initial_devices,
        cached_assignments,
        last_override: None,
        cached_profiles,
    }
}

const IDLE_HOTPLUG_REFRESH_INTERVAL: Duration = Duration::from_secs(3);

fn any_proxy_slot_active(layout: &SharedMemoryLayout, now_ms: u64) -> bool {
    (0..SHARED_SLOT_COUNT).any(|slot_idx| {
        let hb = layout.proxy_heartbeat_ms(slot_idx);
        hb != 0 && now_ms.saturating_sub(hb) <= HEARTBEAT_STALE_MS
    })
}

/// Decides whether the mapper thread should invoke DirectInput `EnumDevices`.
///
/// While a game is actively polling XInput and all known controllers remain connected, periodic
/// `EnumDevices` is skipped completely so USB/HID enumeration never stalls active gameplay
/// (which causes missed taps and over-held shoot/action buttons). Unplugs are detected
/// immediately by `poll_device()`, which marks the device `Disconnected` and re-enables hotplug
/// scanning automatically.
fn should_refresh_devices(
    force_refresh: bool,
    any_proxy_active: bool,
    devices: &[DeviceInfo],
    since_last_refresh: Duration,
) -> bool {
    if force_refresh {
        return true;
    }
    let has_connected = devices.iter().any(|d| d.status == DeviceStatus::Connected);
    let has_disconnected = devices
        .iter()
        .any(|d| d.status == DeviceStatus::Disconnected);
    if any_proxy_active && has_connected && !has_disconnected {
        return false;
    }
    since_last_refresh >= IDLE_HOTPLUG_REFRESH_INTERVAL
}

fn step_mapper_iteration(
    mgr: &mut DirectInputManager,
    layout: &SharedMemoryLayout,
    profiles_dir: &Path,
    shared: &Mutex<SharedMapperState>,
    state: &mut MapperLoopState,
    mut cmds: LoopCommands,
    sleeper: &HighResSleeper,
) {
    let now_ms = tick_count_ms();
    let proxy_active = any_proxy_slot_active(layout, now_ms);
    let mut recompute_profiles = cmds.override_profile != state.last_override;
    if should_refresh_devices(
        cmds.force_refresh,
        proxy_active,
        &state.cached_devices,
        state.last_refresh.elapsed(),
    ) {
        let changed = match mgr.refresh_devices(None) {
            Ok(summary) => summary.changed(),
            Err(err) => {
                logger::log_warn(&format!("Mapper periodic device refresh failed: {err}"));
                false
            }
        };
        state.last_refresh = Instant::now();
        if changed || cmds.force_refresh {
            state.cached_devices = mgr.devices();
            state.cached_assignments =
                assign_devices_to_slots(&state.cached_devices, &mut state.slot_guids);
            recompute_profiles = true;
        }
    }
    if let Some(cal_req) = cmds.cal_req {
        handle_calibration_request(mgr, cal_req, &mut cmds.override_profile);
        recompute_profiles = true;
    }
    if recompute_profiles {
        rebuild_cached_profiles(mgr, profiles_dir, state, cmds.override_profile.as_ref());
    }

    let batch = poll_and_publish_slots(mgr, layout, state, tick_count_ms());
    // Sync immediate unplugs detected by `poll_device` without running `EnumDevices`.
    let latest_devices = mgr.devices();
    if latest_devices != state.cached_devices {
        state.cached_devices = latest_devices;
        state.cached_assignments =
            assign_devices_to_slots(&state.cached_devices, &mut state.slot_guids);
    }
    sync_shared_telemetry(shared, cmds.poll_rate, &state.cached_devices, batch);
    sleeper.sleep(cmds.poll_rate.interval());
}

fn run_mapper_loop(
    shm_name: String,
    profiles_dir: PathBuf,
    stop_flag: Arc<AtomicBool>,
    alive_flag: Arc<AtomicBool>,
    shared: Arc<Mutex<SharedMapperState>>,
    ready_tx: mpsc::Sender<Result<(), String>>,
) {
    let _ = boost_current_thread_priority();
    let sleeper = HighResSleeper::new();

    let shm = match SharedXInputMemory::create_or_open(&shm_name) {
        Ok(mem) => mem,
        Err(err) => {
            alive_flag.store(false, Ordering::Release);
            let _ = ready_tx.send(Err(err));
            return;
        }
    };

    let mut mgr = DirectInputManager::new();
    let mut state = init_mapper_loop_state(&mut mgr, &profiles_dir, &shared);
    shm.layout()
        .init_mapper(current_process_id(), tick_count_ms());
    let _ = ready_tx.send(Ok(()));

    while !stop_flag.load(Ordering::Acquire) && shm.layout().is_mapper_enabled() {
        let Some(cmds) = take_loop_commands(&shared) else {
            break;
        };
        step_mapper_iteration(
            &mut mgr,
            shm.layout(),
            &profiles_dir,
            &shared,
            &mut state,
            cmds,
            &sleeper,
        );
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

    #[test]
    fn should_refresh_skips_enum_during_active_gameplay_with_connected_pad() {
        let connected = DeviceInfo {
            id: "dinput-1".to_string(),
            name: "Twin USB".to_string(),
            vid: 0x0810,
            pid: 0x0001,
            guid: "{11111111-2222-3333-4444-555555555555}".to_string(),
            button_count: 12,
            axis_count: 4,
            pov_count: 1,
            supports_ff: false,
            status: DeviceStatus::Connected,
        };
        let mut disconnected = connected.clone();
        disconnected.status = DeviceStatus::Disconnected;

        // Active game + connected controller -> NEVER stall with EnumDevices automatically
        assert!(!should_refresh_devices(
            false,
            true,
            std::slice::from_ref(&connected),
            Duration::from_secs(60)
        ));
        // Explicit Scan Again always runs
        assert!(should_refresh_devices(
            true,
            true,
            std::slice::from_ref(&connected),
            Duration::from_millis(0)
        ));
        // Unplugged controller during gameplay -> re-enables hotplug scan
        assert!(should_refresh_devices(
            false,
            true,
            std::slice::from_ref(&disconnected),
            Duration::from_secs(4)
        ));
        // Idle desktop (no active game) -> scans every 3s
        assert!(should_refresh_devices(
            false,
            false,
            std::slice::from_ref(&connected),
            Duration::from_secs(3)
        ));
        assert!(!should_refresh_devices(
            false,
            false,
            std::slice::from_ref(&connected),
            Duration::from_secs(1)
        ));
    }
}
