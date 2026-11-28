use std::path::PathBuf;

use crate::raw::{
    BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, CoTaskMemFree, GetLocalTime, MAX_PATH,
    SHBrowseForFolderW, SHGetPathFromIDListW, SYSTEMTIME, from_wide_null, to_wide_null,
};
use crate::window::WindowHandle;

pub fn pick_folder_dialog(owner: &WindowHandle, title: &str) -> Option<PathBuf> {
    let title_w = to_wide_null(title);
    let mut display_buf = [0_u16; MAX_PATH];
    let mut bi = BROWSEINFOW {
        hwndOwner: owner.raw_hwnd(),
        pidlRoot: std::ptr::null(),
        pszDisplayName: display_buf.as_mut_ptr(),
        lpszTitle: title_w.as_ptr(),
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
        lpfn: std::ptr::null(),
        lParam: 0,
        iImage: 0,
    };

    // SAFETY: `bi` and `title_w` stay valid for the synchronous `SHBrowseForFolderW` modal call.
    let pidl = unsafe { SHBrowseForFolderW(&mut bi) };
    if pidl.is_null() {
        return None;
    }

    let mut path_buf = [0_u16; 1024];
    // SAFETY: `pidl` was returned by `SHBrowseForFolderW`; freed unconditionally via `CoTaskMemFree`.
    let ok = unsafe { SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr()) };
    // SAFETY: `pidl` was allocated by the Shell allocator.
    unsafe {
        CoTaskMemFree(pidl);
    }

    if ok == 0 {
        return None;
    }
    let path_str = from_wide_null(&path_buf);
    if path_str.is_empty() {
        None
    } else {
        Some(PathBuf::from(path_str))
    }
}

pub fn today_iso_date() -> String {
    let mut st = SYSTEMTIME::default();
    // SAFETY: `GetLocalTime` populates `st`.
    unsafe {
        GetLocalTime(&mut st);
    }
    format!("{:04}-{:02}-{:02}", st.wYear, st.wMonth, st.wDay)
}

pub fn now_iso_timestamp() -> String {
    let mut st = SYSTEMTIME::default();
    // SAFETY: `GetLocalTime` populates `st`.
    unsafe {
        GetLocalTime(&mut st);
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, st.wMilliseconds
    )
}
