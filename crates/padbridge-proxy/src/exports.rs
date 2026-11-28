use std::ffi::c_void;

use padbridge_xinput::{ERROR_DEVICE_NOT_CONNECTED, ERROR_SUCCESS, XInputState, XInputVibration};

use crate::forward;
use crate::raw::{
    self, BATTERY_LEVEL_FULL, BATTERY_TYPE_WIRED, BOOL, BYTE, DWORD, ERROR_BAD_ARGUMENTS,
    XBOX360_PID, XBOX360_REV, XBOX360_VID, XINPUT_FLAG_GAMEPAD, XInputBatteryInformation,
    XInputCapabilities, XInputCapabilitiesEx, XUSER_MAX_COUNT,
};
use crate::standalone;
use crate::state::{
    build_capabilities, now_ms, query_slot_connection, read_state_common, self_hmodule,
    set_xinput_enabled, try_get_shm,
};

/// # Safety
///
/// `state` must be either null or point to a valid writable `XInputState`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XInputGetState(user_index: u32, state: *mut XInputState) -> DWORD {
    read_state_common(user_index, state, false)
}

/// # Safety
///
/// `state` must be either null or point to a valid writable `XInputState`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XInputGetStateEx(user_index: u32, state: *mut XInputState) -> DWORD {
    read_state_common(user_index, state, true)
}

/// # Safety
///
/// `vibration` must be either null or point to a valid readable `XInputVibration`.
///
/// Note on standalone fallback mode: when `padbridge.exe` is not running and a standalone
/// DirectInput slot is active, this returns `ERROR_SUCCESS` even though rumble output is
/// silently dropped (standalone fallback reports `supports_ff = false` and does not create
/// DirectInput force-feedback effects).
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XInputSetState(
    user_index: u32,
    vibration: *const XInputVibration,
) -> DWORD {
    if vibration.is_null() || user_index >= XUSER_MAX_COUNT {
        return ERROR_BAD_ARGUMENTS;
    }
    // SAFETY: Verified `vibration` is non-null above.
    let vib = unsafe { *vibration };
    let now = now_ms();

    if let Some(shm) = try_get_shm(now)
        && shm.is_mapper_active(now)
    {
        let snap = shm.read_slot_state(user_index as usize, now);
        if !snap.connected {
            return ERROR_DEVICE_NOT_CONNECTED;
        }
        shm.touch_proxy_heartbeat(user_index as usize, now);
        shm.write_rumble(user_index as usize, vib, now);
        return ERROR_SUCCESS;
    }

    if standalone::has_standalone_slot(self_hmodule(), user_index as usize) {
        // Standalone mode has no FF pipeline; acknowledge call cleanly so games do not treat
        // rumble writes as a disconnected controller.
        return ERROR_SUCCESS;
    }

    ERROR_DEVICE_NOT_CONNECTED
}

/// # Safety
///
/// `capabilities` must be either null or point to a valid writable `XInputCapabilities`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XInputGetCapabilities(
    user_index: u32,
    flags: DWORD,
    capabilities: *mut XInputCapabilities,
) -> DWORD {
    if capabilities.is_null()
        || user_index >= XUSER_MAX_COUNT
        || (flags != 0 && (flags & XINPUT_FLAG_GAMEPAD) == 0)
    {
        return ERROR_BAD_ARGUMENTS;
    }

    let now = now_ms();
    let Some(supports_ff) = query_slot_connection(user_index, now) else {
        return ERROR_DEVICE_NOT_CONNECTED;
    };

    let caps = build_capabilities(supports_ff);
    // SAFETY: Caller passed a non-null writable `*mut XInputCapabilities`.
    unsafe {
        capabilities.write(caps);
    }
    ERROR_SUCCESS
}

#[unsafe(no_mangle)]
pub extern "system" fn XInputEnable(enable: BOOL) {
    set_xinput_enabled(enable != 0);
    forward::forward_enable(self_hmodule(), enable);
}

/// # Safety
///
/// Pointers are written for connected emulated slots or forwarded to the system XInput DLL.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XInputGetDSoundAudioDeviceGuids(
    user_index: DWORD,
    dsound_render_guid: *mut raw::GUID,
    dsound_capture_guid: *mut raw::GUID,
) -> DWORD {
    if user_index < XUSER_MAX_COUNT && query_slot_connection(user_index, now_ms()).is_some() {
        // SAFETY: Null-checked output pointers for wired controller without audio headset.
        unsafe {
            if !dsound_render_guid.is_null() {
                dsound_render_guid.write(raw::GUID::default());
            }
            if !dsound_capture_guid.is_null() {
                dsound_capture_guid.write(raw::GUID::default());
            }
        }
        return ERROR_SUCCESS;
    }
    forward::forward_dsound_audio(
        self_hmodule(),
        user_index,
        dsound_render_guid,
        dsound_capture_guid,
    )
}

/// # Safety
///
/// `battery_information` is written for connected emulated slots or forwarded to system XInput DLL.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XInputGetBatteryInformation(
    user_index: DWORD,
    dev_type: BYTE,
    battery_information: *mut c_void,
) -> DWORD {
    if !battery_information.is_null()
        && user_index < XUSER_MAX_COUNT
        && query_slot_connection(user_index, now_ms()).is_some()
    {
        let info = XInputBatteryInformation {
            battery_type: BATTERY_TYPE_WIRED,
            battery_level: BATTERY_LEVEL_FULL,
        };
        // SAFETY: `battery_information` points to `XINPUT_BATTERY_INFORMATION` (2 bytes).
        unsafe {
            battery_information
                .cast::<XInputBatteryInformation>()
                .write(info);
        }
        return ERROR_SUCCESS;
    }
    forward::forward_battery(self_hmodule(), user_index, dev_type, battery_information)
}

/// # Safety
///
/// `keystroke` is always forwarded directly to the underlying system XInput DLL (emulated
/// DirectInput slots do not synthesize `XINPUT_KEYSTROKE` events).
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XInputGetKeystroke(
    user_index: DWORD,
    reserved: DWORD,
    keystroke: *mut c_void,
) -> DWORD {
    forward::forward_keystroke(self_hmodule(), user_index, reserved, keystroke)
}

/// # Safety
///
/// Buffer pointers are populated for connected emulated slots or forwarded to system XInput DLL.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn XInputGetAudioDeviceIds(
    user_index: DWORD,
    render_device_id: *mut u16,
    render_count: *mut DWORD,
    capture_device_id: *mut u16,
    capture_count: *mut DWORD,
) -> DWORD {
    if user_index < XUSER_MAX_COUNT && query_slot_connection(user_index, now_ms()).is_some() {
        // SAFETY: Reports empty audio device IDs (no headset attached) for emulated controller.
        unsafe {
            if !render_device_id.is_null() && !render_count.is_null() && *render_count > 0 {
                *render_device_id = 0;
            }
            if !render_count.is_null() {
                *render_count = 0;
            }
            if !capture_device_id.is_null() && !capture_count.is_null() && *capture_count > 0 {
                *capture_device_id = 0;
            }
            if !capture_count.is_null() {
                *capture_count = 0;
            }
        }
        return ERROR_SUCCESS;
    }
    forward::forward_audio_ids(
        self_hmodule(),
        user_index,
        render_device_id,
        render_count,
        capture_device_id,
        capture_count,
    )
}

/// # Safety
///
/// Forwarded directly to ordinal `@101` of the underlying system XInput DLL.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn PadBridgeForwardOrd101(
    user_index: DWORD,
    flags: DWORD,
    unreserved: *mut c_void,
) -> DWORD {
    forward::forward_ord101(self_hmodule(), user_index, flags, unreserved)
}

#[unsafe(no_mangle)]
pub extern "system" fn PadBridgeForwardOrd102(user_index: DWORD) -> DWORD {
    forward::forward_ord102(self_hmodule(), user_index)
}

#[unsafe(no_mangle)]
pub extern "system" fn PadBridgeForwardOrd103(user_index: DWORD) -> DWORD {
    forward::forward_ord103(self_hmodule(), user_index)
}

/// # Safety
///
/// Forwarded directly to ordinal `@104` of the underlying system XInput DLL.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn PadBridgeForwardOrd104(
    user_index: DWORD,
    info: *mut c_void,
) -> DWORD {
    forward::forward_ord104(self_hmodule(), user_index, info)
}

/// # Safety
///
/// Implements `XInputGetCapabilitiesEx` (`xinput1_4.dll` ordinal `@108`):
/// `DWORD WINAPI XInputGetCapabilitiesEx(DWORD unk1, DWORD dwUserIndex, DWORD dwFlags, XINPUT_CAPABILITIES_EX *pCapabilities)`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn PadBridgeForwardOrd108(
    unk1: DWORD,
    user_index: DWORD,
    flags: DWORD,
    caps_ex: *mut c_void,
) -> DWORD {
    if caps_ex.is_null() || user_index >= XUSER_MAX_COUNT {
        return ERROR_BAD_ARGUMENTS;
    }
    if flags != 0 && (flags & XINPUT_FLAG_GAMEPAD) == 0 {
        return ERROR_BAD_ARGUMENTS;
    }

    if let Some(supports_ff) = query_slot_connection(user_index, now_ms()) {
        let out = XInputCapabilitiesEx {
            capabilities: build_capabilities(supports_ff),
            vendor_id: XBOX360_VID,
            product_id: XBOX360_PID,
            revision_id: XBOX360_REV,
            reserved: 0,
            unk: 0,
        };
        // SAFETY: `caps_ex` is non-null and points to caller-allocated `XINPUT_CAPABILITIES_EX` (32 bytes).
        unsafe {
            caps_ex.cast::<XInputCapabilitiesEx>().write(out);
        }
        return ERROR_SUCCESS;
    }

    forward::forward_ord108(self_hmodule(), unk1, user_index, flags, caps_ex)
}

/// # Safety
///
/// Forwarded directly to ordinal `@109` of the underlying system XInput DLL.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn PadBridgeForwardOrd109(
    user_index: DWORD,
    info: *mut c_void,
) -> DWORD {
    forward::forward_ord109(self_hmodule(), user_index, info)
}
