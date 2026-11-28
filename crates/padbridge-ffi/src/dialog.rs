use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::raw::{
    BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, CF_UNICODETEXT, CloseClipboard,
    CloseHandle, CoTaskMemFree, CreateToolhelp32Snapshot, DWORD, EmptyClipboard, GMEM_MOVEABLE,
    GetForegroundWindow, GetLocalTime, GetOpenFileNameW, GetWindowThreadProcessId, GlobalAlloc,
    GlobalFree, GlobalLock, GlobalUnlock, INVALID_HANDLE_VALUE, MAX_PATH, OFN_EXPLORER,
    OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW, OpenClipboard,
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESSENTRY32W, Process32FirstW,
    Process32NextW, QueryFullProcessImageNameW, SHBrowseForFolderW, SHGetPathFromIDListW,
    SW_SHOWNORMAL_FALLBACK, SYSTEMTIME, SetClipboardData, ShellExecuteW, TH32CS_SNAPPROCESS,
    from_wide_null, to_wide_null,
};
use crate::window::WindowHandle;

pub fn pick_game_exe_dialog(owner: &WindowHandle, title: &str) -> Option<PathBuf> {
    let title_w = to_wide_null(title);
    // Double-null-terminated Win32 filter string: "Game Executable (*.exe)\0*.exe\0All Files (*.*)\0*.*\0\0"
    let mut filter_w: Vec<u16> = Vec::new();
    for part in ["Game Executable (*.exe)", "*.exe", "All Files (*.*)", "*.*"] {
        filter_w.extend(part.encode_utf16());
        filter_w.push(0);
    }
    filter_w.push(0);

    let mut file_buf = [0_u16; 1024];
    let def_ext = to_wide_null("exe");

    // SAFETY: Zero-initialized `OPENFILENAMEW` with exact `lStructSize` and valid stack buffers.
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = size_of::<OPENFILENAMEW>() as DWORD;
    ofn.hwndOwner = owner.raw_hwnd();
    ofn.lpstrFilter = filter_w.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = file_buf.as_mut_ptr();
    ofn.nMaxFile = file_buf.len() as DWORD;
    ofn.lpstrTitle = title_w.as_ptr();
    ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    ofn.lpstrDefExt = def_ext.as_ptr();

    // SAFETY: Modal Win32 common file open dialog; all pointers stay valid until return.
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }

    let path_str = from_wide_null(&file_buf);
    if path_str.is_empty() {
        None
    } else {
        Some(PathBuf::from(path_str))
    }
}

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

pub fn query_process_exe_path(pid: u32) -> Option<PathBuf> {
    if pid == 0 {
        return None;
    }
    // SAFETY: Opens process with minimal `PROCESS_QUERY_LIMITED_INFORMATION` rights (no admin needed).
    let hproc = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if hproc.is_null() {
        return None;
    }

    let mut buf = [0_u16; 1024];
    let mut size = buf.len() as DWORD;
    // SAFETY: Queries full Win32 path of `hproc` into `buf` and always closes `hproc`.
    let ok = unsafe {
        let r = QueryFullProcessImageNameW(hproc, 0, buf.as_mut_ptr(), &mut size);
        CloseHandle(hproc);
        r
    };
    if ok == 0 || size == 0 {
        return None;
    }

    let path = from_wide_null(&buf[..size as usize]);
    if path.is_empty() {
        None
    } else {
        Some(PathBuf::from(path))
    }
}

pub fn foreground_process_exe_path() -> Option<(u32, PathBuf)> {
    // SAFETY: Queries the current foreground window and its owning process ID.
    let pid = unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut out_pid: DWORD = 0;
        GetWindowThreadProcessId(hwnd, &mut out_pid);
        out_pid
    };
    query_process_exe_path(pid).map(|p| (pid, p))
}

/// Scans running processes via `CreateToolhelp32Snapshot` and returns `(pid, exe_path)` only for
/// newly observed PIDs not yet in `seen_pids` (pruning dead PIDs automatically).
pub fn scan_new_process_exe_paths(seen_pids: &mut HashSet<u32>) -> Vec<(u32, PathBuf)> {
    // SAFETY: `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)` takes a lightweight kernel snapshot.
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap.is_null() || snap == INVALID_HANDLE_VALUE {
        return Vec::new();
    }

    let mut current_pids = HashSet::with_capacity(seen_pids.len().max(64));
    let mut newly_spawned = Vec::new();

    // SAFETY: Zero-initialized `PROCESSENTRY32W` with `dwSize` set before `Process32FirstW`.
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<PROCESSENTRY32W>() as DWORD;

    // SAFETY: Iterates process snapshot with valid `snap` handle and `entry` struct, closing `snap` at end.
    unsafe {
        let mut ok = Process32FirstW(snap, &mut entry);
        while ok != 0 {
            let pid = entry.th32ProcessID;
            if pid != 0 {
                current_pids.insert(pid);
                if !seen_pids.contains(&pid)
                    && let Some(path) = query_process_exe_path(pid)
                {
                    newly_spawned.push((pid, path));
                }
            }
            ok = Process32NextW(snap, &mut entry);
        }
        CloseHandle(snap);
    }

    *seen_pids = current_pids;
    newly_spawned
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

pub fn open_folder_in_explorer(path: &Path) -> bool {
    let dir = if path.is_file() {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    let op_w = to_wide_null("explore");
    let path_w = to_wide_null(&dir.to_string_lossy());
    // SAFETY: `ShellExecuteW` opens Windows Explorer for `path_w` with null parent and params.
    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op_w.as_ptr(),
            path_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL_FALLBACK,
        )
    };
    (res as usize) > 32
}

pub fn copy_text_to_clipboard(text: &str) -> bool {
    let wide = to_wide_null(text);
    let byte_len = wide.len() * size_of::<u16>();
    // SAFETY: Opens clipboard owned by current task; always closed on exit path.
    if unsafe { OpenClipboard(std::ptr::null_mut()) } == 0 {
        return false;
    }
    // SAFETY: Empties clipboard before placing newly allocated UTF-16 buffer.
    unsafe {
        EmptyClipboard();
    }
    // SAFETY: Allocates moveable global memory required by `SetClipboardData(CF_UNICODETEXT)`.
    let hmem = unsafe { GlobalAlloc(GMEM_MOVEABLE, byte_len) };
    if hmem.is_null() {
        // SAFETY: Clipboard is open and must be closed before returning.
        unsafe {
            CloseClipboard();
        }
        return false;
    }
    // SAFETY: Locks `hmem`, copies `wide` UTF-16 bytes, and unlocks before handing to clipboard.
    let ptr = unsafe { GlobalLock(hmem) } as *mut u16;
    if ptr.is_null() {
        // SAFETY: Frees unowned `hmem` and closes clipboard on lock failure.
        unsafe {
            GlobalFree(hmem);
            CloseClipboard();
        }
        return false;
    }
    // SAFETY: `ptr` points to `byte_len` writable bytes matching `wide.len()` `u16`s.
    unsafe {
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        GlobalUnlock(hmem);
    }
    // SAFETY: Transfers ownership of `hmem` to the system clipboard on success.
    let ok = unsafe { !SetClipboardData(CF_UNICODETEXT, hmem).is_null() };
    if !ok {
        // SAFETY: System did not take ownership of `hmem`, so free it here.
        unsafe {
            GlobalFree(hmem);
        }
    }
    // SAFETY: Always close the opened clipboard.
    unsafe {
        CloseClipboard();
    }
    ok
}
