use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, AtomicUsize, Ordering};

use padbridge_xinput::shm::{SHARED_MEMORY_NAME, SharedMemoryLayout};
use padbridge_xinput::{
    ERROR_DEVICE_NOT_CONNECTED, ERROR_SUCCESS, XInputGamepad, XInputState, XInputVibration,
};

use crate::raw::{
    CloseHandle, DWORD, ERROR_BAD_ARGUMENTS, FILE_MAP_ALL_ACCESS, GetTickCount64, HANDLE, HMODULE,
    MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, XINPUT_CAPS_FFB_SUPPORTED,
    XINPUT_DEVSUBTYPE_GAMEPAD, XINPUT_DEVTYPE_GAMEPAD, XInputCapabilities, XUSER_MAX_COUNT,
    to_wide_null,
};
use crate::standalone;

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

pub(crate) fn set_self_module(hmodule: HMODULE) {
    SELF_MODULE.store(hmodule.expose_provenance(), Ordering::Release);
}

pub(crate) fn self_hmodule() -> HMODULE {
    std::ptr::with_exposed_provenance_mut(SELF_MODULE.load(Ordering::Acquire))
}

pub(crate) fn set_xinput_enabled(enabled: bool) {
    XINPUT_ENABLED.store(enabled, Ordering::Release);
}

pub(crate) fn now_ms() -> u64 {
    // SAFETY: `GetTickCount64` takes no pointers and returns monotonic ms.
    unsafe { GetTickCount64() }
}

/// Releases the mapped shared memory view on `DLL_PROCESS_DETACH`.
///
/// Known teardown caveat: `SHM_PTR` is cleared before dropping `SHM_STORAGE`, so a concurrent
/// worker thread that already loaded a `&'static SharedMemoryLayout` reference via `try_get_shm`
/// could race with `UnmapViewOfFile` if the host calls `FreeLibrary` while XInput threads are
/// still active. During normal process exit Windows freezes/terminates other threads before
/// detach, and games do not unload `xinput*.dll` mid-frame.
pub(crate) fn detach_shm() {
    SHM_PTR.store(std::ptr::null_mut(), Ordering::Release);
    if let Ok(mut guard) = SHM_STORAGE.lock() {
        *guard = None;
    }
}

pub(crate) fn try_get_shm(now: u64) -> Option<&'static SharedMemoryLayout> {
    let ptr = SHM_PTR.load(Ordering::Acquire);
    if !ptr.is_null() {
        // SAFETY: `ptr` remains mapped inside `SHM_STORAGE` until `DLL_PROCESS_DETACH`.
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

pub(crate) fn query_slot_connection(user_index: u32, now: u64) -> Option<bool> {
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

pub(crate) fn build_capabilities(supports_ff: bool) -> XInputCapabilities {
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

pub(crate) fn read_state_common(
    user_index: u32,
    state: *mut XInputState,
    include_guide: bool,
) -> DWORD {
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
