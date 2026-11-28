#![allow(
    non_camel_case_types,
    non_snake_case,
    dead_code,
    clippy::upper_case_acronyms
)]

use std::ffi::c_void;

use padbridge_xinput::{XInputGamepad, XInputVibration};

pub type BOOL = i32;
pub type BYTE = u8;
pub type WORD = u16;
pub type DWORD = u32;
pub type LONG = i32;
pub type ULONG = u32;
pub type HRESULT = i32;
pub type HANDLE = *mut c_void;
pub type HINSTANCE = *mut c_void;
pub type HMODULE = *mut c_void;
pub type HWND = *mut c_void;
pub type FARPROC = *const c_void;
pub type LPCSTR = *const u8;

pub const MAX_PATH: usize = 260;
pub const DLL_PROCESS_DETACH: DWORD = 0;
pub const DLL_PROCESS_ATTACH: DWORD = 1;

pub const FILE_MAP_ALL_ACCESS: DWORD = 0x000F_001F;

pub const ERROR_BAD_ARGUMENTS: DWORD = 160;
pub const ERROR_CALL_NOT_IMPLEMENTED: DWORD = 120;

pub const XINPUT_DEVTYPE_GAMEPAD: BYTE = 0x01;
pub const XINPUT_DEVSUBTYPE_GAMEPAD: BYTE = 0x01;
pub const XINPUT_CAPS_FFB_SUPPORTED: WORD = 0x0001;
pub const XINPUT_FLAG_GAMEPAD: DWORD = 0x0000_0001;
pub const XUSER_MAX_COUNT: u32 = 4;

pub const BATTERY_TYPE_WIRED: BYTE = 0x01;
pub const BATTERY_LEVEL_FULL: BYTE = 0x03;

pub const XBOX360_VID: WORD = 0x045E;
pub const XBOX360_PID: WORD = 0x028E;
pub const XBOX360_REV: WORD = 0x0114;

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct GUID {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XInputCapabilities {
    pub ty: BYTE,
    pub sub_type: BYTE,
    pub flags: WORD,
    pub gamepad: XInputGamepad,
    pub vibration: XInputVibration,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XInputCapabilitiesEx {
    pub capabilities: XInputCapabilities,
    pub vendor_id: WORD,
    pub product_id: WORD,
    pub revision_id: WORD,
    pub reserved: WORD,
    pub unk: DWORD,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XInputBatteryInformation {
    pub battery_type: BYTE,
    pub battery_level: BYTE,
}

pub fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide_null(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn DisableThreadLibraryCalls(hLibModule: HMODULE) -> BOOL;
    pub fn GetModuleHandleW(lpModuleName: *const u16) -> HMODULE;
    pub fn GetModuleFileNameW(hModule: HMODULE, lpFilename: *mut u16, nSize: DWORD) -> DWORD;
    pub fn GetSystemDirectoryW(lpBuffer: *mut u16, uSize: DWORD) -> DWORD;
    pub fn LoadLibraryW(lpLibFileName: *const u16) -> HMODULE;
    pub fn GetProcAddress(hModule: HMODULE, lpProcName: LPCSTR) -> FARPROC;
    pub fn FreeLibrary(hLibModule: HMODULE) -> BOOL;
    pub fn OpenFileMappingW(
        dwDesiredAccess: DWORD,
        bInheritHandle: BOOL,
        lpName: *const u16,
    ) -> HANDLE;
    pub fn MapViewOfFile(
        hFileMappingObject: HANDLE,
        dwDesiredAccess: DWORD,
        dwFileOffsetHigh: DWORD,
        dwFileOffsetLow: DWORD,
        dwNumberOfBytesToMap: usize,
    ) -> *mut c_void;
    pub fn UnmapViewOfFile(lpBaseAddress: *const c_void) -> BOOL;
    pub fn CloseHandle(hObject: HANDLE) -> BOOL;
    pub fn GetTickCount64() -> u64;
}

#[cfg(test)]
mod tests {
    use core::mem::size_of;

    use super::*;

    #[test]
    fn xinput_capabilities_size_matches_sdk() {
        assert_eq!(size_of::<XInputCapabilities>(), 20);
        assert_eq!(size_of::<XInputCapabilitiesEx>(), 32);
        assert_eq!(size_of::<XInputBatteryInformation>(), 2);
    }
}
