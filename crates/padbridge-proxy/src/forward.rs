use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::OnceLock;

use padbridge_xinput::ERROR_DEVICE_NOT_CONNECTED;

use crate::raw::{
    BOOL, BYTE, DWORD, ERROR_CALL_NOT_IMPLEMENTED, FARPROC, FreeLibrary, GUID, GetModuleFileNameW,
    GetProcAddress, GetSystemDirectoryW, HMODULE, LoadLibraryW, from_wide_null, to_wide_null,
};

type EnableFn = unsafe extern "system" fn(BOOL);
type GetDSoundAudioFn = unsafe extern "system" fn(DWORD, *mut GUID, *mut GUID) -> DWORD;
type GetBatteryFn = unsafe extern "system" fn(DWORD, BYTE, *mut c_void) -> DWORD;
type GetKeystrokeFn = unsafe extern "system" fn(DWORD, DWORD, *mut c_void) -> DWORD;
type GetAudioDeviceIdsFn =
    unsafe extern "system" fn(DWORD, *mut u16, *mut DWORD, *mut u16, *mut DWORD) -> DWORD;
type Ord101Fn = unsafe extern "system" fn(DWORD, DWORD, *mut c_void) -> DWORD;
type Ord102Fn = unsafe extern "system" fn(DWORD) -> DWORD;
type Ord103Fn = unsafe extern "system" fn(DWORD) -> DWORD;
type Ord104Fn = unsafe extern "system" fn(DWORD, *mut c_void) -> DWORD;
type Ord108Fn = unsafe extern "system" fn(DWORD, DWORD, DWORD, *mut c_void) -> DWORD;
type Ord109Fn = unsafe extern "system" fn(DWORD, *mut c_void) -> DWORD;

pub struct SystemXInput {
    module: HMODULE,
    pub enable: Option<EnableFn>,
    pub get_dsound_audio: Option<GetDSoundAudioFn>,
    pub get_battery: Option<GetBatteryFn>,
    pub get_keystroke: Option<GetKeystrokeFn>,
    pub get_audio_ids: Option<GetAudioDeviceIdsFn>,
    pub ord101: Option<Ord101Fn>,
    pub ord102: Option<Ord102Fn>,
    pub ord103: Option<Ord103Fn>,
    pub ord104: Option<Ord104Fn>,
    pub ord108: Option<Ord108Fn>,
    pub ord109: Option<Ord109Fn>,
}

// SAFETY: Loaded system XInput DLL module handle and exported function pointers remain valid
// for the lifetime of the process and are safe to share across threads.
unsafe impl Send for SystemXInput {}
// SAFETY: Function pointers inside `SystemXInput` are read-only once resolved.
unsafe impl Sync for SystemXInput {}

impl Drop for SystemXInput {
    fn drop(&mut self) {
        if !self.module.is_null() {
            // SAFETY: `self.module` was obtained from `LoadLibraryW`.
            unsafe {
                FreeLibrary(self.module);
            }
        }
    }
}

static SYSTEM_DLL: OnceLock<Option<SystemXInput>> = OnceLock::new();

pub fn own_module_path(module: HMODULE) -> Option<PathBuf> {
    if module.is_null() {
        return None;
    }
    let mut buf = [0_u16; 1024];
    // SAFETY: `buf` is a writable UTF-16 buffer of length `buf.len()`.
    let len = unsafe { GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as DWORD) };
    if len == 0 || (len as usize) >= buf.len() {
        return None;
    }
    Some(PathBuf::from(from_wide_null(&buf[..len as usize])))
}

fn system_directory() -> Option<PathBuf> {
    let mut buf = [0_u16; 512];
    // SAFETY: `buf` is a writable UTF-16 buffer of length `buf.len()`.
    let len = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as DWORD) };
    if len == 0 || (len as usize) >= buf.len() {
        return None;
    }
    Some(PathBuf::from(from_wide_null(&buf[..len as usize])))
}

unsafe fn resolve_named<T>(module: HMODULE, name: &std::ffi::CStr) -> Option<T> {
    // SAFETY: Caller guarantees `module` is valid and `T` matches the exact exported C ABI signature.
    let proc: FARPROC = unsafe { GetProcAddress(module, name.as_ptr().cast::<u8>()) };
    if proc.is_null() {
        None
    } else {
        // SAFETY: Caller guarantees `T` is a function pointer matching the exported Windows XInput API.
        Some(unsafe { std::mem::transmute_copy(&proc) })
    }
}

unsafe fn resolve_ordinal<T>(module: HMODULE, ordinal: usize) -> Option<T> {
    let ord_ptr = std::ptr::without_provenance::<u8>(ordinal);
    // SAFETY: `MAKEINTRESOURCEA(ordinal)` has high word 0; `module` is valid.
    let proc: FARPROC = unsafe { GetProcAddress(module, ord_ptr) };
    if proc.is_null() {
        None
    } else {
        // SAFETY: Caller guarantees `T` matches the exported Windows ordinal signature.
        Some(unsafe { std::mem::transmute_copy(&proc) })
    }
}

fn load_system_xinput(self_module: HMODULE) -> Option<SystemXInput> {
    let sys_dir = system_directory()?;
    let own_name = own_module_path(self_module)
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "xinput1_3.dll".to_string());

    let lower = own_name.to_ascii_lowercase();
    let candidates: Vec<&str> = match lower.as_str() {
        "xinput1_4.dll" => vec!["xinput1_4.dll"],
        "xinput9_1_0.dll" => vec!["xinput9_1_0.dll", "xinput1_4.dll"],
        _ => vec!["xinput1_3.dll", "xinput1_4.dll"],
    };

    let mut module = std::ptr::null_mut();
    for cand in candidates {
        let full = sys_dir.join(cand);
        let wide = to_wide_null(&full.to_string_lossy());
        // SAFETY: `wide` is null-terminated UTF-16 pointing to `<SystemDir>\<xinput*.dll>`.
        let h = unsafe { LoadLibraryW(wide.as_ptr()) };
        if !h.is_null() {
            module = h;
            break;
        }
    }
    if module.is_null() {
        return None;
    }

    // SAFETY: `module` is a loaded Windows XInput system DLL; signatures match Microsoft XInput ABI.
    unsafe {
        Some(SystemXInput {
            module,
            enable: resolve_named(module, c"XInputEnable"),
            get_dsound_audio: resolve_named(module, c"XInputGetDSoundAudioDeviceGuids"),
            get_battery: resolve_named(module, c"XInputGetBatteryInformation"),
            get_keystroke: resolve_named(module, c"XInputGetKeystroke"),
            get_audio_ids: resolve_named(module, c"XInputGetAudioDeviceIds"),
            ord101: resolve_ordinal(module, 101),
            ord102: resolve_ordinal(module, 102),
            ord103: resolve_ordinal(module, 103),
            ord104: resolve_ordinal(module, 104),
            ord108: resolve_ordinal(module, 108),
            ord109: resolve_ordinal(module, 109),
        })
    }
}

pub fn get_system_xinput(self_module: HMODULE) -> Option<&'static SystemXInput> {
    SYSTEM_DLL
        .get_or_init(|| load_system_xinput(self_module))
        .as_ref()
}

pub fn forward_enable(self_module: HMODULE, enable: BOOL) {
    if let Some(sys) = get_system_xinput(self_module)
        && let Some(f) = sys.enable
    {
        // SAFETY: `f` is `XInputEnable` resolved from the real system DLL.
        unsafe {
            f(enable);
        }
    }
}

pub fn forward_dsound_audio(
    self_module: HMODULE,
    user_index: DWORD,
    render_guid: *mut GUID,
    capture_guid: *mut GUID,
) -> DWORD {
    if let Some(sys) = get_system_xinput(self_module)
        && let Some(f) = sys.get_dsound_audio
    {
        // SAFETY: Forwards arguments verbatim to system `XInputGetDSoundAudioDeviceGuids`.
        return unsafe { f(user_index, render_guid, capture_guid) };
    }
    ERROR_DEVICE_NOT_CONNECTED
}

pub fn forward_battery(
    self_module: HMODULE,
    user_index: DWORD,
    dev_type: BYTE,
    battery_info: *mut c_void,
) -> DWORD {
    if let Some(sys) = get_system_xinput(self_module)
        && let Some(f) = sys.get_battery
    {
        // SAFETY: Forwards arguments verbatim to system `XInputGetBatteryInformation`.
        return unsafe { f(user_index, dev_type, battery_info) };
    }
    ERROR_DEVICE_NOT_CONNECTED
}

pub fn forward_keystroke(
    self_module: HMODULE,
    user_index: DWORD,
    reserved: DWORD,
    keystroke: *mut c_void,
) -> DWORD {
    if let Some(sys) = get_system_xinput(self_module)
        && let Some(f) = sys.get_keystroke
    {
        // SAFETY: Forwards arguments verbatim to system `XInputGetKeystroke`.
        return unsafe { f(user_index, reserved, keystroke) };
    }
    ERROR_DEVICE_NOT_CONNECTED
}

pub fn forward_audio_ids(
    self_module: HMODULE,
    user_index: DWORD,
    render_id: *mut u16,
    render_count: *mut DWORD,
    capture_id: *mut u16,
    capture_count: *mut DWORD,
) -> DWORD {
    if let Some(sys) = get_system_xinput(self_module)
        && let Some(f) = sys.get_audio_ids
    {
        // SAFETY: Forwards arguments verbatim to system `XInputGetAudioDeviceIds`.
        return unsafe {
            f(
                user_index,
                render_id,
                render_count,
                capture_id,
                capture_count,
            )
        };
    }
    ERROR_DEVICE_NOT_CONNECTED
}

pub fn forward_ord101(
    self_module: HMODULE,
    user_index: DWORD,
    flags: DWORD,
    unreserved: *mut c_void,
) -> DWORD {
    if let Some(sys) = get_system_xinput(self_module)
        && let Some(f) = sys.ord101
    {
        // SAFETY: Forwards arguments verbatim to system ordinal `@101`.
        return unsafe { f(user_index, flags, unreserved) };
    }
    ERROR_CALL_NOT_IMPLEMENTED
}

pub fn forward_ord102(self_module: HMODULE, user_index: DWORD) -> DWORD {
    if let Some(sys) = get_system_xinput(self_module)
        && let Some(f) = sys.ord102
    {
        // SAFETY: Forwards argument verbatim to system ordinal `@102`.
        return unsafe { f(user_index) };
    }
    ERROR_CALL_NOT_IMPLEMENTED
}

pub fn forward_ord103(self_module: HMODULE, user_index: DWORD) -> DWORD {
    if let Some(sys) = get_system_xinput(self_module)
        && let Some(f) = sys.ord103
    {
        // SAFETY: Forwards argument verbatim to system ordinal `@103`.
        return unsafe { f(user_index) };
    }
    ERROR_CALL_NOT_IMPLEMENTED
}

pub fn forward_ord104(self_module: HMODULE, user_index: DWORD, info: *mut c_void) -> DWORD {
    if let Some(sys) = get_system_xinput(self_module)
        && let Some(f) = sys.ord104
    {
        // SAFETY: Forwards arguments verbatim to system ordinal `@104`.
        return unsafe { f(user_index, info) };
    }
    ERROR_CALL_NOT_IMPLEMENTED
}

pub fn forward_ord108(
    self_module: HMODULE,
    user_index: DWORD,
    flags: DWORD,
    reserved: DWORD,
    caps: *mut c_void,
) -> DWORD {
    if let Some(sys) = get_system_xinput(self_module)
        && let Some(f) = sys.ord108
    {
        // SAFETY: Forwards arguments verbatim to system ordinal `@108`.
        return unsafe { f(user_index, flags, reserved, caps) };
    }
    ERROR_CALL_NOT_IMPLEMENTED
}

pub fn forward_ord109(self_module: HMODULE, user_index: DWORD, info: *mut c_void) -> DWORD {
    if let Some(sys) = get_system_xinput(self_module)
        && let Some(f) = sys.ord109
    {
        // SAFETY: Forwards arguments verbatim to system ordinal `@109`.
        return unsafe { f(user_index, info) };
    }
    ERROR_CALL_NOT_IMPLEMENTED
}
