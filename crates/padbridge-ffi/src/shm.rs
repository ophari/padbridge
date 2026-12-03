use std::ffi::c_void;
use std::time::Duration;

use padbridge_xinput::shm::SharedMemoryLayout;

use crate::raw::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CloseHandle, CreateFileMappingW, CreateWaitableTimerExW,
    FILE_MAP_ALL_ACCESS, GetCurrentProcessId, GetCurrentThread, GetTickCount64, HANDLE, INFINITE,
    INVALID_HANDLE_VALUE, MapViewOfFile, OpenFileMappingW, PAGE_READWRITE, SetThreadPriority,
    SetWaitableTimer, THREAD_PRIORITY_HIGHEST, TIMER_ALL_ACCESS, UnmapViewOfFile,
    WaitForSingleObject, to_wide_null,
};

/// High-resolution Win32 waitable timer (`CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`) so the mapper
/// thread sleeps accurately for 1–4 ms instead of Windows' default 15.6 ms timer granularity.
pub struct HighResSleeper {
    timer: HANDLE,
}

impl Default for HighResSleeper {
    fn default() -> Self {
        Self::new()
    }
}

impl HighResSleeper {
    pub fn new() -> Self {
        // SAFETY: Standard Win32 waitable timer creation; null handle falls back to `thread::sleep`.
        let timer = unsafe {
            CreateWaitableTimerExW(
                std::ptr::null(),
                std::ptr::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            )
        };
        Self { timer }
    }

    pub fn sleep(&self, duration: Duration) {
        if self.timer.is_null() {
            std::thread::sleep(duration);
            return;
        }
        let ticks_100ns = (duration.as_nanos() / 100).clamp(1, i64::MAX as u128) as i64;
        let due_time = -ticks_100ns;
        // SAFETY: `self.timer` is a valid waitable timer handle and `due_time` is relative 100ns units.
        let armed = unsafe {
            SetWaitableTimer(
                self.timer,
                &due_time,
                0,
                std::ptr::null(),
                std::ptr::null(),
                0,
            ) != 0
        };
        if armed {
            // SAFETY: Waits until the armed timer fires.
            unsafe {
                WaitForSingleObject(self.timer, INFINITE);
            }
        } else {
            std::thread::sleep(duration);
        }
    }
}

impl Drop for HighResSleeper {
    fn drop(&mut self) {
        if !self.timer.is_null() {
            // SAFETY: `self.timer` was created by `CreateWaitableTimerExW` and is owned by `self`.
            unsafe {
                CloseHandle(self.timer);
            }
        }
    }
}

/// Raises the calling thread's scheduling priority to `THREAD_PRIORITY_HIGHEST` so fullscreen
/// games and Windows background throttling do not add input jitter to the mapper polling loop.
pub fn boost_current_thread_priority() -> bool {
    // SAFETY: `GetCurrentThread` returns a pseudo-handle valid for `SetThreadPriority`.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) != 0 }
}

pub fn tick_count_ms() -> u64 {
    // SAFETY: `GetTickCount64` takes no pointers and always returns monotonic system uptime in ms.
    unsafe { GetTickCount64() }
}

pub fn current_process_id() -> u32 {
    // SAFETY: `GetCurrentProcessId` takes no arguments and returns the caller's PID.
    unsafe { GetCurrentProcessId() }
}

pub struct SharedXInputMemory {
    handle: HANDLE,
    view: *mut c_void,
}

// SAFETY: Win32 file-mapping handles and mapped views are valid across threads in the same process,
// and `SharedMemoryLayout` uses exclusively atomic fields for concurrent access.
unsafe impl Send for SharedXInputMemory {}

// SAFETY: Concurrent access through `&SharedXInputMemory` only yields `&SharedMemoryLayout`,
// whose concurrent fields are all atomic (`Sync`).
unsafe impl Sync for SharedXInputMemory {}

impl SharedXInputMemory {
    pub fn create_or_open(name: &str) -> Result<Self, String> {
        let wide = to_wide_null(name);
        let size = size_of::<SharedMemoryLayout>() as u32;
        // SAFETY: `wide` is null-terminated UTF-16; `INVALID_HANDLE_VALUE` creates pagefile-backed named shared memory.
        let handle = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE,
                0,
                size,
                wide.as_ptr(),
            )
        };
        if handle.is_null() {
            return Err(format!("CreateFileMappingW('{name}') failed"));
        }

        // SAFETY: Maps `size_of::<SharedMemoryLayout>()` bytes of the valid mapping object.
        let view = unsafe { MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, size as usize) };
        if view.is_null() {
            // SAFETY: Close `handle` before returning error.
            unsafe {
                CloseHandle(handle);
            }
            return Err(format!("MapViewOfFile('{name}') failed"));
        }

        Ok(Self { handle, view })
    }

    pub fn open_existing(name: &str) -> Result<Self, String> {
        let wide = to_wide_null(name);
        // SAFETY: `wide` is a null-terminated UTF-16 mapping object name.
        let handle = unsafe { OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, wide.as_ptr()) };
        if handle.is_null() {
            return Err(format!("OpenFileMappingW('{name}') failed"));
        }

        let size = size_of::<SharedMemoryLayout>();
        // SAFETY: Maps `size_of::<SharedMemoryLayout>()` bytes from the existing mapping object.
        let view = unsafe { MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, size) };
        if view.is_null() {
            // SAFETY: Close `handle` before returning error.
            unsafe {
                CloseHandle(handle);
            }
            return Err(format!("MapViewOfFile('{name}') failed"));
        }

        Ok(Self { handle, view })
    }

    pub fn layout(&self) -> &SharedMemoryLayout {
        // SAFETY: `self.view` is a page-aligned Win32 `MapViewOfFile` buffer of at least
        // `size_of::<SharedMemoryLayout>()` bytes kept mapped until `Drop`. All shared fields
        // inside `SharedMemoryLayout` are atomic.
        unsafe { &*self.view.cast::<SharedMemoryLayout>() }
    }
}

impl Drop for SharedXInputMemory {
    fn drop(&mut self) {
        if !self.view.is_null() {
            // SAFETY: `self.view` was returned by `MapViewOfFile`.
            unsafe {
                UnmapViewOfFile(self.view);
            }
            self.view = std::ptr::null_mut();
        }
        if !self.handle.is_null() {
            // SAFETY: `self.handle` was returned by `CreateFileMappingW` / `OpenFileMappingW`.
            unsafe {
                CloseHandle(self.handle);
            }
            self.handle = std::ptr::null_mut();
        }
    }
}

#[cfg(test)]
mod tests {
    use padbridge_xinput::{XINPUT_GAMEPAD_B, XInputGamepad, XInputVibration};

    use super::*;

    #[test]
    fn windows_shared_memory_round_trip_and_rumble() {
        let name = format!("Local\\PadBridgeShmTest_{}", current_process_id());
        let writer = SharedXInputMemory::create_or_open(&name).expect("create mapping");
        let reader = SharedXInputMemory::open_existing(&name).expect("open existing mapping");

        let now = tick_count_ms();
        writer.layout().init_mapper(current_process_id(), now);
        assert!(reader.layout().is_mapper_active(now));

        let gp = XInputGamepad {
            w_buttons: XINPUT_GAMEPAD_B,
            b_left_trigger: 12,
            b_right_trigger: 240,
            s_thumb_lx: -12_000,
            s_thumb_ly: 25_000,
            s_thumb_rx: 5_000,
            s_thumb_ry: -5_000,
        };
        writer.layout().write_slot_state(0, true, true, gp, now + 5);

        let snap = reader.layout().read_slot_state(0, now + 10);
        assert!(snap.connected);
        assert!(snap.supports_ff);
        assert_eq!(snap.state.dw_packet_number, 1);
        assert_eq!(snap.state.gamepad, gp);

        reader.layout().write_rumble(
            0,
            XInputVibration {
                w_left_motor_speed: 55_000,
                w_right_motor_speed: 22_000,
            },
            now + 12,
        );
        let rumble = writer.layout().read_rumble(0);
        assert_eq!(rumble.seq, 1);
        assert_eq!(rumble.left, 55_000);
        assert_eq!(rumble.right, 22_000);

        writer.layout().stop_mapper();
        assert!(!reader.layout().is_mapper_active(now + 15));
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn proxy_dll_x64_exports_state_rumble_caps_and_enable() {
        use core::ffi::c_void;
        use std::path::PathBuf;

        use padbridge_xinput::shm::SHARED_MEMORY_NAME;
        use padbridge_xinput::{
            ERROR_DEVICE_NOT_CONNECTED, ERROR_SUCCESS, XINPUT_GAMEPAD_A, XInputState,
        };

        use crate::raw::{FreeLibrary, GetProcAddress, LoadLibraryW};

        #[repr(C)]
        #[derive(Default)]
        struct Caps {
            ty: u8,
            sub_type: u8,
            flags: u16,
            gamepad: XInputGamepad,
            vibration: XInputVibration,
        }

        type GetStateFn = unsafe extern "system" fn(u32, *mut XInputState) -> u32;
        type SetStateFn = unsafe extern "system" fn(u32, *const XInputVibration) -> u32;
        type GetCapsFn = unsafe extern "system" fn(u32, u32, *mut Caps) -> u32;
        type EnableFn = unsafe extern "system" fn(i32);

        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let workspace_root = manifest.parent().unwrap().parent().unwrap();
        let built_dll = workspace_root
            .join("target")
            .join("debug")
            .join("padbridge_proxy.dll");
        if !built_dll.is_file() {
            let status = std::process::Command::new("cargo")
                .args(["build", "-p", "padbridge-proxy"])
                .current_dir(workspace_root)
                .status()
                .expect("build padbridge-proxy");
            assert!(status.success());
        }

        let temp_dir =
            std::env::temp_dir().join(format!("padbridge_proxy_test_{}", current_process_id()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();
        let test_dll = temp_dir.join("xinput1_3.dll");
        std::fs::copy(&built_dll, &test_dll).unwrap();

        let shm = SharedXInputMemory::create_or_open(SHARED_MEMORY_NAME).expect("shm create");
        let now = tick_count_ms();
        shm.layout().init_mapper(current_process_id(), now);

        let wide = to_wide_null(&test_dll.to_string_lossy());
        // SAFETY: Loads the newly built `padbridge-proxy` DLL copied as `xinput1_3.dll`.
        let hmod = unsafe { LoadLibraryW(wide.as_ptr()) };
        assert!(!hmod.is_null(), "LoadLibraryW failed for proxy DLL");

        // SAFETY: Resolves exported functions from loaded proxy DLL.
        let (get_state, get_state_ex, set_state, get_caps, enable) = unsafe {
            let p_gs = GetProcAddress(hmod, c"XInputGetState".as_ptr().cast::<u8>());
            let p_ex = GetProcAddress(hmod, std::ptr::without_provenance::<u8>(100));
            let p_ss = GetProcAddress(hmod, c"XInputSetState".as_ptr().cast::<u8>());
            let p_gc = GetProcAddress(hmod, c"XInputGetCapabilities".as_ptr().cast::<u8>());
            let p_en = GetProcAddress(hmod, c"XInputEnable".as_ptr().cast::<u8>());
            assert!(!p_gs.is_null());
            assert!(!p_ex.is_null(), "ordinal @100 must be exported");
            assert!(!p_ss.is_null());
            assert!(!p_gc.is_null());
            assert!(!p_en.is_null());
            (
                std::mem::transmute::<*const c_void, GetStateFn>(p_gs),
                std::mem::transmute::<*const c_void, GetStateFn>(p_ex),
                std::mem::transmute::<*const c_void, SetStateFn>(p_ss),
                std::mem::transmute::<*const c_void, GetCapsFn>(p_gc),
                std::mem::transmute::<*const c_void, EnableFn>(p_en),
            )
        };

        // 1. Empty slot returns ERROR_DEVICE_NOT_CONNECTED
        let mut st = XInputState::default();
        // SAFETY: Valid `XInputState` out-pointer.
        assert_eq!(unsafe { get_state(0, &mut st) }, ERROR_DEVICE_NOT_CONNECTED);

        // 2. Write state including Guide (0x0400) + A (0x1000)
        let gp = XInputGamepad {
            w_buttons: XINPUT_GAMEPAD_A | 0x0400,
            b_left_trigger: 180,
            b_right_trigger: 90,
            s_thumb_lx: 12_000,
            s_thumb_ly: -24_000,
            s_thumb_rx: -1_000,
            s_thumb_ry: 2_000,
        };
        shm.layout()
            .write_slot_state(0, true, true, gp, tick_count_ms());

        // SAFETY: Valid `XInputState` out-pointer.
        assert_eq!(unsafe { get_state(0, &mut st) }, ERROR_SUCCESS);
        assert_eq!(st.gamepad.w_buttons, XINPUT_GAMEPAD_A);
        assert_eq!(st.gamepad.b_left_trigger, 180);
        assert_eq!(st.gamepad.s_thumb_lx, 12_000);

        // @100 preserves Guide button
        // SAFETY: Valid `XInputState` out-pointer.
        assert_eq!(unsafe { get_state_ex(0, &mut st) }, ERROR_SUCCESS);
        assert_eq!(st.gamepad.w_buttons, XINPUT_GAMEPAD_A | 0x0400);

        // 3. Capabilities report gamepad + FFB
        let mut caps = Caps::default();
        // SAFETY: Valid `Caps` out-pointer.
        assert_eq!(unsafe { get_caps(0, 1, &mut caps) }, ERROR_SUCCESS);
        assert_eq!(caps.ty, 1);
        assert_eq!(caps.sub_type, 1);
        assert_eq!(caps.flags, 1);

        // 4. Rumble round-trip
        let vib = XInputVibration {
            w_left_motor_speed: 45_000,
            w_right_motor_speed: 15_000,
        };
        // SAFETY: Valid `XInputVibration` pointer.
        assert_eq!(unsafe { set_state(0, &vib) }, ERROR_SUCCESS);
        let rumble = shm.layout().read_rumble(0);
        assert_eq!(rumble.left, 45_000);
        assert_eq!(rumble.right, 15_000);
        assert!(shm.layout().proxy_heartbeat_ms(0) > 0);

        // 5. XInputEnable(0) zeros output, XInputEnable(1) restores
        // SAFETY: Standard Win32 XInputEnable calls.
        unsafe {
            enable(0);
            assert_eq!(get_state(0, &mut st), ERROR_SUCCESS);
            assert_eq!(st.gamepad, XInputGamepad::default());
            enable(1);
            assert_eq!(get_state(0, &mut st), ERROR_SUCCESS);
            assert_eq!(st.gamepad.w_buttons, XINPUT_GAMEPAD_A);
        }

        // 6. Mapper stop -> ERROR_DEVICE_NOT_CONNECTED
        shm.layout().stop_mapper();
        // SAFETY: Valid `XInputState` out-pointer.
        assert_eq!(unsafe { get_state(0, &mut st) }, ERROR_DEVICE_NOT_CONNECTED);

        // SAFETY: Unloads test DLL module.
        unsafe {
            FreeLibrary(hmod);
        }
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn high_res_sleeper_achieves_sub_10ms_sleep() {
        let sleeper = HighResSleeper::new();
        let t0 = std::time::Instant::now();
        for _ in 0..5 {
            sleeper.sleep(Duration::from_millis(2));
        }
        let avg_ms = t0.elapsed().as_secs_f64() * 1000.0 / 5.0;
        assert!(
            avg_ms < 10.0,
            "HighResSleeper average 2ms sleep was too slow: {avg_ms:.2}ms"
        );
    }
}
