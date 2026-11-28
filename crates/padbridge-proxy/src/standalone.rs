use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use padbridge_core::config::parse_profile_file;
use padbridge_core::mapping::{MappingProfile, map_input};
use padbridge_core::state::{DeviceInfo, DeviceStatus, RawInputState};
use padbridge_ffi::{
    DISCL_BACKGROUND, DISCL_NONEXCLUSIVE, DirectInput8, DirectInputDevice, EnumeratedDevice,
    RawJoyState2,
};
use padbridge_xinput::{XInputGamepad, XInputState};

use crate::forward::own_module_path;
use crate::raw::HMODULE;

const MAX_SLOTS: usize = 4;

struct StandaloneSlot {
    dev: DirectInputDevice,
    profile: MappingProfile,
    packet_number: u32,
    last_gamepad: XInputGamepad,
}

struct StandaloneContext {
    // Field order matters: devices drop & release before `DirectInput8`.
    slots: Vec<StandaloneSlot>,
    _di: DirectInput8,
}

// SAFETY: `StandaloneContext` is stored inside `STANDALONE`'s `Mutex`, serializing all COM calls
// and preventing concurrent aliasing of DirectInput handles across threads.
unsafe impl Send for StandaloneContext {}

static STANDALONE: OnceLock<Mutex<Option<StandaloneContext>>> = OnceLock::new();

pub fn read_standalone_slot(self_module: HMODULE, slot_index: usize) -> Option<XInputState> {
    if slot_index >= MAX_SLOTS {
        return None;
    }
    let lock = STANDALONE.get_or_init(|| Mutex::new(init_standalone(self_module)));
    let mut guard = lock.lock().ok()?;
    let ctx = guard.as_mut()?;
    let slot = ctx.slots.get_mut(slot_index)?;
    let joy = slot.dev.poll_state().ok()?;
    Some(map_slot_sample(
        &slot.profile,
        &mut slot.packet_number,
        &mut slot.last_gamepad,
        &joy,
    ))
}

pub fn has_standalone_slot(self_module: HMODULE, slot_index: usize) -> bool {
    if slot_index >= MAX_SLOTS {
        return false;
    }
    let lock = STANDALONE.get_or_init(|| Mutex::new(init_standalone(self_module)));
    lock.lock()
        .is_ok_and(|g| g.as_ref().is_some_and(|ctx| slot_index < ctx.slots.len()))
}

fn init_standalone(self_module: HMODULE) -> Option<StandaloneContext> {
    let local_profile = find_local_profile(self_module)?;
    let di = DirectInput8::new().ok()?;
    let found = di.enum_game_controllers_fast().ok()?;
    if found.is_empty() {
        return None;
    }

    let slots: Vec<StandaloneSlot> = found
        .iter()
        .take(MAX_SLOTS)
        .filter_map(|dev_info| open_standalone_slot(&di, dev_info, &local_profile))
        .collect();
    if slots.is_empty() {
        return None;
    }

    Some(StandaloneContext { slots, _di: di })
}

fn find_local_profile(self_module: HMODULE) -> Option<MappingProfile> {
    let dll_path = own_module_path(self_module)?;
    find_local_profile_in_dir(dll_path.parent()?)
}

fn find_local_profile_in_dir(dir: &Path) -> Option<MappingProfile> {
    let preferred = dir.join("padbridge.padbridge");
    if preferred.is_file()
        && let Ok(p) = parse_profile_file(&preferred)
    {
        return Some(p);
    }
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p: PathBuf = entry.path();
        if p.extension().and_then(|s| s.to_str()) == Some("padbridge")
            && let Ok(profile) = parse_profile_file(&p)
        {
            return Some(profile);
        }
    }
    None
}

fn open_standalone_slot(
    di: &DirectInput8,
    dev_info: &EnumeratedDevice,
    local_profile: &MappingProfile,
) -> Option<StandaloneSlot> {
    let dev = di.open_device(dev_info.instance_guid).ok()?;
    let _ = dev.set_cooperative_level(None, DISCL_NONEXCLUSIVE | DISCL_BACKGROUND);
    let _ = dev.set_deadzone(0);
    let _ = dev.set_axis_range(-32768, 32767);
    let _ = dev.acquire();

    Some(StandaloneSlot {
        dev,
        profile: select_profile_for_device(local_profile, dev_info),
        packet_number: 0,
        last_gamepad: XInputGamepad::default(),
    })
}

fn select_profile_for_device(
    local_profile: &MappingProfile,
    dev_info: &EnumeratedDevice,
) -> MappingProfile {
    if (local_profile.device_vid == 0 && local_profile.device_pid == 0)
        || (local_profile.device_vid == dev_info.vid && local_profile.device_pid == dev_info.pid)
    {
        return local_profile.clone();
    }
    MappingProfile::for_device(&DeviceInfo {
        id: String::new(),
        name: dev_info.instance_name.clone(),
        vid: dev_info.vid,
        pid: dev_info.pid,
        guid: String::new(),
        button_count: 12,
        axis_count: 4,
        pov_count: 1,
        supports_ff: false,
        status: DeviceStatus::Connected,
    })
}

fn raw_joy_to_input_state(joy: &RawJoyState2) -> RawInputState {
    RawInputState {
        axes: joy.axes,
        povs: [joy.povs[0], joy.povs[1]],
        buttons: joy.buttons,
    }
}

fn map_slot_sample(
    profile: &MappingProfile,
    packet_number: &mut u32,
    last_gamepad: &mut XInputGamepad,
    joy: &RawJoyState2,
) -> XInputState {
    let mut raw = raw_joy_to_input_state(joy);
    profile.calibration.apply(&mut raw);
    let mapped = map_input(&raw, profile);
    let gp = XInputGamepad::from(&mapped);
    if gp != *last_gamepad || *packet_number == 0 {
        *last_gamepad = gp;
        *packet_number = packet_number.wrapping_add(1).max(1);
    }
    XInputState {
        dw_packet_number: *packet_number,
        gamepad: gp,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use padbridge_core::config::save_profile_file;
    use padbridge_ffi::DeviceGuid;
    use padbridge_xinput::XINPUT_GAMEPAD_A;

    fn sample_enum_device(name: &str, vid: u16, pid: u16) -> EnumeratedDevice {
        let data1 = (vid as u32) | ((pid as u32) << 16);
        let guid = DeviceGuid::from_raw_parts(data1, 0, 0, [0; 8]);
        EnumeratedDevice {
            instance_guid: guid,
            product_guid: guid,
            instance_name: name.to_string(),
            product_name: name.to_string(),
            vid,
            pid,
            dev_type: 0,
            button_count: 12,
            axis_count: 4,
            pov_count: 1,
            supports_ff: false,
        }
    }

    #[test]
    fn find_local_profile_prefers_padbridge_cfg_then_fallback_file() {
        let dir = std::env::temp_dir().join(format!("padbridge_sa_prof_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert!(find_local_profile_in_dir(&dir).is_none());

        let mut alt = MappingProfile::default_generic();
        alt.name = "Alternate".to_string();
        save_profile_file(&dir.join("custom.padbridge"), &alt).unwrap();
        assert_eq!(find_local_profile_in_dir(&dir).unwrap().name, "Alternate");

        let mut preferred = MappingProfile::default_generic();
        preferred.name = "Preferred".to_string();
        save_profile_file(&dir.join("padbridge.padbridge"), &preferred).unwrap();
        assert_eq!(find_local_profile_in_dir(&dir).unwrap().name, "Preferred");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn select_profile_matches_vid_pid_or_generates_device_default() {
        let mut local = MappingProfile::default_generic();
        local.name = "CustomLocal".to_string();
        local.device_vid = 0x0810;
        local.device_pid = 0x0001;

        let matching = sample_enum_device("Twin USB Gamepad", 0x0810, 0x0001);
        assert_eq!(
            select_profile_for_device(&local, &matching).name,
            "CustomLocal"
        );

        let other = sample_enum_device("Other Pad", 0x1234, 0x5678);
        let fallback = select_profile_for_device(&local, &other);
        assert_eq!(fallback.device_vid, 0x1234);
        assert_eq!(fallback.device_pid, 0x5678);
    }

    #[test]
    fn map_slot_sample_maps_input_and_tracks_packet_number() {
        let profile = MappingProfile::default_generic();
        let mut pkt = 0u32;
        let mut last = XInputGamepad::default();

        let idle = RawJoyState2::default();
        let st1 = map_slot_sample(&profile, &mut pkt, &mut last, &idle);
        assert_eq!(st1.dw_packet_number, 1);
        assert_eq!(st1.gamepad.w_buttons, 0);

        let st2 = map_slot_sample(&profile, &mut pkt, &mut last, &idle);
        assert_eq!(st2.dw_packet_number, 1);

        let mut pressed = RawJoyState2::default();
        pressed.buttons[0] = true;
        let st3 = map_slot_sample(&profile, &mut pkt, &mut last, &pressed);
        assert_eq!(st3.dw_packet_number, 2);
        assert_eq!(st3.gamepad.w_buttons & XINPUT_GAMEPAD_A, XINPUT_GAMEPAD_A);
    }

    #[test]
    fn out_of_range_slot_returns_none_and_false() {
        assert!(read_standalone_slot(std::ptr::null_mut(), MAX_SLOTS).is_none());
        assert!(!has_standalone_slot(std::ptr::null_mut(), MAX_SLOTS));
    }
}
