mod forward;
mod raw;
mod standalone;

use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, AtomicUsize, Ordering};

use padbridge_xinput::shm::{SHARED_MEMORY_NAME, SharedMemoryLayout};
use padbridge_xinput::{
    ERROR_DEVICE_NOT_CONNECTED, ERROR_SUCCESS, XInputGamepad, XInputState, XInputVibration,
};

use crate::raw::{
    BATTERY_LEVEL_FULL, BATTERY_TYPE_WIRED, BOOL, BYTE, CloseHandle, DLL_PROCESS_ATTACH,
    DLL_PROCESS_DETACH, DWORD, DisableThreadLibraryCalls, ERROR_BAD_ARGUMENTS, FILE_MAP_ALL_ACCESS,
    GetTickCount64, HANDLE, HMODULE, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, XBOX360_PID,
    XBOX360_REV, XBOX360_VID, XINPUT_CAPS_FFB_SUPPORTED, XINPUT_DEVSUBTYPE_GAMEPAD,
    XINPUT_DEVTYPE_GAMEPAD, XINPUT_FLAG_GAMEPAD, XInputBatteryInformation, XInputCapabilities,
    XInputCapabilitiesEx, XUSER_MAX_COUNT, to_wide_null,
};

const GUIDE_MASK: u16 = 0x0400;

struct MappedShm {
    handle: HANDLE,
    view: *mut c_void,
}

// SAFETY: Win32 mapping handle & view are process-wide and `SharedMemoryLayout` is entirely atomic.
unsafe impl Send for MappedShm {}

impl Drop for MappedShm {
    fn drop(&mut self) {
        // SAFETY: Cleans up mapped view and file-mapping handle once.
        unsafe {
            if !self.view.is_null() {
                UnmapViewOfFile(self.view);
            }
            if !self.handle.is_null() {
                CloseHandle(self.handle);
            }
        }
    }
}

static SELF_MODULE: AtomicUsize = AtomicUsize::new(0);
static XINPUT_ENABLED: AtomicBool = AtomicBool::new(true);
static SHM_PTR: AtomicPtr<SharedMemoryLayout> = AtomicPtr::new(std::ptr::null_mut());
static LAST_SHM_PROBE_MS: AtomicU64 = AtomicU64::new(0);
static SHM_STORAGE: Mutex<Option<MappedShm>> = Mutex::new(None);

fn self_hmodule() -> HMODULE {
    std::ptr::with_exposed_provenance_mut(SELF_MODULE.load(Ordering::Acquire))
}

fn now_ms() -> u64 {
    // SAFETY: `GetTickCount64` takes no pointers and returns monotonic ms.
    unsafe { GetTickCount64() }
}

fn try_get_shm(now: u64) -> Option<&'static SharedMemoryLayout> {
    let ptr = SHM_PTR.load(Ordering::Acquire);
    if !ptr.is_null() {
        // SAFETY: `ptr` remains mapped inside `SHM_STORAGE` until DLL detach.
        return Some(unsafe { &*ptr });
    }

    let last = LAST_SHM_PROBE_MS.load(Ordering::Relaxed);
    if now.saturating_sub(last) < 250 {
        return None;
    }
    LAST_SHM_PROBE_MS.store(now, Ordering::Relaxed);

    let Ok(mut guard) = SHM_STORAGE.lock() else {
        return None;
    };
    let ptr_again = SHM_PTR.load(Ordering::Acquire);
    if !ptr_again.is_null() {
        // SAFETY: Initialized concurrently before lock acquisition.
        return Some(unsafe { &*ptr_again });
    }

    let wide = to_wide_null(SHARED_MEMORY_NAME);
    // SAFETY: Opens existing named shared memory created by `padbridge.exe`.
    let handle = unsafe { OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, wide.as_ptr()) };
    if handle.is_null() {
        return None;
    }
    // SAFETY: Maps `size_of::<SharedMemoryLayout>()` bytes of the mapping.
    let view = unsafe {
        MapViewOfFile(
            handle,
            FILE_MAP_ALL_ACCESS,
            0,
            0,
            size_of::<SharedMemoryLayout>(),
        )
    };
    if view.is_null() {
        // SAFETY: Close `handle` on map failure.
        unsafe {
            CloseHandle(handle);
        }
        return None;
    }

    let layout_ptr = view.cast::<SharedMemoryLayout>();
    *guard = Some(MappedShm { handle, view });
    SHM_PTR.store(layout_ptr, Ordering::Release);
    // SAFETY: `layout_ptr` is valid and owned by `SHM_STORAGE`.
    Some(unsafe { &*layout_ptr })
}

fn query_slot_connection(user_index: u32, now: u64) -> Option<bool> {
    if user_index >= XUSER_MAX_COUNT {
        return None;
    }
    if let Some(shm) = try_get_shm(now)
        && shm.is_mapper_active(now)
    {
        let snap = shm.read_slot_state(user_index as usize, now);
        if snap.connected {
            shm.touch_proxy_heartbeat(user_index as usize, now);
            return Some(snap.supports_ff);
        }
        return None;
    }
    if standalone::has_standalone_slot(self_hmodule(), user_index as usize) {
        return Some(false);
    }
    None
}

fn build_capabilities(supports_ff: bool) -> XInputCapabilities {
    XInputCapabilities {
        ty: XINPUT_DEVTYPE_GAMEPAD,
        sub_type: XINPUT_DEVSUBTYPE_GAMEPAD,
        flags: if supports_ff {
            XINPUT_CAPS_FFB_SUPPORTED
        } else {
            0
        },
        gamepad: XInputGamepad {
            w_buttons: 0xFFFF,
            b_left_trigger: 0xFF,
            b_right_trigger: 0xFF,
            s_thumb_lx: -1,
            s_thumb_ly: -1,
            s_thumb_rx: -1,
            s_thumb_ry: -1,
        },
        vibration: XInputVibration {
            w_left_motor_speed: if supports_ff { 0xFF } else { 0 },
            w_right_motor_speed: if supports_ff { 0xFF } else { 0 },
        },
    }
}

fn read_state_common(user_index: u32, state: *mut XInputState, include_guide: bool) -> DWORD {
    if state.is_null() || user_index >= XUSER_MAX_COUNT {
        return ERROR_BAD_ARGUMENTS;
    }

    let now = now_ms();
    let enabled = XINPUT_ENABLED.load(Ordering::Acquire);

    if let Some(shm) = try_get_shm(now)
        && shm.is_mapper_active(now)
    {
        let snap = shm.read_slot_state(user_index as usize, now);
        if !snap.connected {
            return ERROR_DEVICE_NOT_CONNECTED;
        }
        shm.touch_proxy_heartbeat(user_index as usize, now);
        let mut out = snap.state;
        if !enabled {
            out.gamepad = XInputGamepad::default();
        } else if !include_guide {
            out.gamepad.w_buttons &= !GUIDE_MASK;
        }
        // SAFETY: Caller passed a non-null writable `*mut XInputState`.
        unsafe {
            state.write(out);
        }
        return ERROR_SUCCESS;
    }

    // Fallback standalone mode when mapper process is not running (FR-OUT-6).
    if let Some(mut st) = standalone::read_standalone_slot(self_hmodule(), user_index as usize) {
        if !enabled {
            st.gamepad = XInputGamepad::default();
        } else if !include_guide {
            st.gamepad.w_buttons &= !GUIDE_MASK;
        }
        // SAFETY: Caller passed a non-null writable `*mut XInputState`.
        unsafe {
            state.write(st);
        }
        return ERROR_SUCCESS;
    }

    ERROR_DEVICE_NOT_CONNECTED
}

/// # Safety
///
/// Windows DLL entry point called by the OS loader.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllMain(
    hinst_dll: HMODULE,
    fdw_reason: DWORD,
    _lpv_reserved: *mut c_void,
) -> BOOL {
    match fdw_reason {
        DLL_PROCESS_ATTACH => {
            SELF_MODULE.store(hinst_dll.expose_provenance(), Ordering::Release);
            // SAFETY: Disables `DLL_THREAD_ATTACH`/`DETACH` notifications for lower overhead.
            unsafe {
                DisableThreadLibraryCalls(hinst_dll);
            }
        }
        DLL_PROCESS_DETACH => {
            SHM_PTR.store(std::ptr::null_mut(), Ordering::Release);
            if let Ok(mut guard) = SHM_STORAGE.lock() {
                *guard = None;
            }
        }
        _ => {}
    }
    1
}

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
    XINPUT_ENABLED.store(enable != 0, Ordering::Release);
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
/// `keystroke` is forwarded directly to the underlying system XInput DLL.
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
