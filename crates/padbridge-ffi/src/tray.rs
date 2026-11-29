use crate::raw::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, GetModuleHandleW, HWND, MF_SEPARATOR,
    MF_STRING, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    POINT, SetForegroundWindow, Shell_NotifyIconW, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
    UINT, WM_APP, copy_wide_fixed, to_wide_null,
};
use crate::window::load_app_icon;

pub(crate) const WM_TRAY_CALLBACK: UINT = WM_APP + 1;
pub(crate) const TRAY_ICON_ID: UINT = 1;

#[derive(Clone, Debug)]
pub enum TrayMenuItem {
    Action { id: u32, label: String },
    Separator,
}

pub(crate) fn add_tray_icon(hwnd: HWND, tooltip: &str) -> bool {
    // SAFETY: `GetModuleHandleW(null)` returns the current executable module handle.
    let h_instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    let h_icon = load_app_icon(h_instance, 16);
    let mut nid = NOTIFYICONDATAW {
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY_CALLBACK,
        hIcon: h_icon,
        ..Default::default()
    };
    copy_wide_fixed(&mut nid.szTip, tooltip);
    // SAFETY: `nid` is initialized with valid window and callback message ID.
    unsafe { Shell_NotifyIconW(NIM_ADD, &nid) != 0 }
}

pub(crate) fn update_tray_tooltip(hwnd: HWND, tooltip: &str) {
    if hwnd.is_null() {
        return;
    }
    let mut nid = NOTIFYICONDATAW {
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        uFlags: NIF_TIP,
        ..Default::default()
    };
    copy_wide_fixed(&mut nid.szTip, tooltip);
    // SAFETY: `nid` has valid `cbSize` and `hWnd` for modifying the registered tray icon.
    unsafe {
        Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

pub(crate) fn remove_tray_icon(hwnd: HWND) {
    let nid = NOTIFYICONDATAW {
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        ..Default::default()
    };
    // SAFETY: Removes tray icon before posting quit.
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

pub(crate) fn show_tray_popup(hwnd: HWND, items: &[TrayMenuItem]) -> Option<u32> {
    if items.is_empty() {
        return None;
    }
    // SAFETY: Creates a popup menu destroyed before returning.
    let hmenu = unsafe { CreatePopupMenu() };
    if hmenu.is_null() {
        return None;
    }

    for item in items {
        append_tray_menu_item(hmenu, item);
    }

    let mut pt = POINT::default();
    // SAFETY: Populates cursor screen coordinates and brings owner window to foreground.
    unsafe {
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
    }
    // SAFETY: `TPM_RETURNCMD` returns the chosen command ID synchronously.
    let cmd = unsafe {
        TrackPopupMenu(
            hmenu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        )
    };
    // SAFETY: Popup menu is no longer needed.
    unsafe {
        DestroyMenu(hmenu);
    }

    (cmd > 0).then_some(cmd as u32)
}

fn append_tray_menu_item(hmenu: crate::raw::HMENU, item: &TrayMenuItem) {
    match item {
        TrayMenuItem::Action { id, label } => {
            let wide = to_wide_null(label);
            // SAFETY: `hmenu` and `wide` are valid for `AppendMenuW`.
            unsafe {
                AppendMenuW(hmenu, MF_STRING, *id as usize, wide.as_ptr());
            }
        }
        TrayMenuItem::Separator => {
            // SAFETY: Separator entry needs no string pointer.
            unsafe {
                AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
            }
        }
    }
}
