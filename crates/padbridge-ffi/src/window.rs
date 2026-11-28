use std::cell::RefCell;
use std::ffi::c_void;

use crate::canvas::Canvas;
use crate::raw::{
    AppendMenuW, BeginPaint, BitBlt, CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, CreateCompatibleBitmap,
    CreateCompatibleDC, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DeleteDC, DeleteObject,
    DestroyMenu, DestroyWindow, DispatchMessageW, EndPaint, GWLP_USERDATA, GetClientRect,
    GetCursorPos, GetMessageW, GetModuleHandleW, GetWindowLongPtrW, HBRUSH, HWND, IDC_ARROW,
    IDI_APPLICATION, IDOK, InvalidateRect, KillTimer, LPARAM, LRESULT, LoadCursorW, LoadIconW,
    MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_OKCANCEL, MF_SEPARATOR, MF_STRING, MSG,
    MessageBoxW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    PAINTSTRUCT, POINT, PostQuitMessage, RECT, RegisterClassExW, SRCCOPY, SW_HIDE, SW_RESTORE,
    SW_SHOW, SelectObject, SetForegroundWindow, SetTimer, SetWindowLongPtrW, Shell_NotifyIconW,
    ShowWindow, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, UINT,
    UpdateWindow, WM_APP, WM_CLOSE, WM_CREATE, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_RBUTTONUP, WM_SIZE,
    WM_TIMER, WNDCLASSEXW, WPARAM, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    copy_wide_fixed, get_x_lparam, get_y_lparam, to_wide_null,
};

const WM_TRAY_CALLBACK: UINT = WM_APP + 1;
const TRAY_ICON_ID: UINT = 1;
const TIMER_ID: usize = 1;

pub struct WindowConfig {
    pub title: String,
    pub width: i32,
    pub height: i32,
    pub tray_tooltip: String,
    pub timer_ms: u32,
}

#[derive(Clone, Debug)]
pub enum TrayMenuItem {
    Action { id: u32, label: String },
    Separator,
}

#[derive(Copy, Clone, Debug)]
pub enum AppEvent {
    Created,
    MouseDown { x: i32, y: i32 },
    MouseMove { x: i32, y: i32 },
    Timer,
    TrayLeftClick,
    TrayRightClick,
    TrayMenuCommand(u32),
    CloseRequested,
}

pub trait WindowHandler {
    fn paint(&mut self, canvas: &mut Canvas<'_>);
    fn on_event(&mut self, event: AppEvent, window: &WindowHandle);
    fn tray_menu_items(&self) -> Vec<TrayMenuItem>;
}

#[derive(Clone)]
pub struct WindowHandle {
    hwnd: HWND,
}

impl WindowHandle {
    pub(crate) fn raw_hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn invalidate(&self) {
        if !self.hwnd.is_null() {
            // SAFETY: `self.hwnd` is a valid window owned by the UI thread.
            unsafe {
                InvalidateRect(self.hwnd, std::ptr::null(), 0);
            }
        }
    }

    pub fn show(&self) {
        if !self.hwnd.is_null() {
            // SAFETY: `self.hwnd` is a valid window handle; restores and brings to foreground.
            unsafe {
                ShowWindow(self.hwnd, SW_RESTORE);
                ShowWindow(self.hwnd, SW_SHOW);
                SetForegroundWindow(self.hwnd);
            }
        }
    }

    pub fn hide(&self) {
        if !self.hwnd.is_null() {
            // SAFETY: `self.hwnd` is a valid window handle.
            unsafe {
                ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    pub fn quit(&self) {
        if !self.hwnd.is_null() {
            // SAFETY: `DestroyWindow` triggers `WM_DESTROY`, deleting the tray icon and posting quit.
            unsafe {
                DestroyWindow(self.hwnd);
            }
        }
    }

    pub fn set_tray_tooltip(&self, tooltip: &str) {
        if self.hwnd.is_null() {
            return;
        }
        let mut nid = NOTIFYICONDATAW {
            hWnd: self.hwnd,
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

    pub fn confirm_warning(&self, title: &str, message: &str) -> bool {
        let title_w = to_wide_null(title);
        let msg_w = to_wide_null(message);
        // SAFETY: `title_w` and `msg_w` are null-terminated UTF-16 buffers; `self.hwnd` is valid.
        let res = unsafe {
            MessageBoxW(
                self.hwnd,
                msg_w.as_ptr(),
                title_w.as_ptr(),
                MB_OKCANCEL | MB_ICONWARNING,
            )
        };
        res == IDOK
    }

    pub fn show_info(&self, title: &str, message: &str) {
        let title_w = to_wide_null(title);
        let msg_w = to_wide_null(message);
        // SAFETY: `title_w` and `msg_w` are null-terminated UTF-16 buffers; `self.hwnd` is valid.
        unsafe {
            MessageBoxW(
                self.hwnd,
                msg_w.as_ptr(),
                title_w.as_ptr(),
                MB_OK | MB_ICONINFORMATION,
            );
        }
    }
}

struct WindowInner<H: WindowHandler> {
    handler: H,
    tray_tooltip: String,
    timer_ms: u32,
    tray_added: bool,
}

pub fn run_window<H: WindowHandler>(config: WindowConfig, handler: H) -> Result<(), String> {
    let class_name = to_wide_null("PadBridgePrototypeWindowClass");
    let title = to_wide_null(&config.title);

    // SAFETY: `GetModuleHandleW(null)` returns the current executable module handle.
    let h_instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    // SAFETY: Standard system icon and arrow cursor handles.
    let h_icon = unsafe { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) };
    // SAFETY: Standard system arrow cursor handle.
    let h_cursor = unsafe { LoadCursorW(std::ptr::null_mut(), IDC_ARROW) };

    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as UINT,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wnd_proc::<H>),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: h_instance,
        hIcon: h_icon,
        hCursor: h_cursor,
        hbrBackground: std::ptr::null_mut() as HBRUSH,
        lpszMenuName: std::ptr::null(),
        lpszClassName: class_name.as_ptr(),
        hIconSm: h_icon,
    };

    // SAFETY: `wc` is fully initialized with valid pointers for the duration of `RegisterClassExW`.
    let atom = unsafe { RegisterClassExW(&wc) };
    if atom == 0 {
        return Err("RegisterClassExW failed".to_string());
    }

    let state = Box::new(RefCell::new(WindowInner {
        handler,
        tray_tooltip: config.tray_tooltip,
        timer_ms: config.timer_ms.max(16),
        tray_added: false,
    }));
    let state_ptr = Box::into_raw(state);

    // SAFETY: `state_ptr` is passed to `WM_NCCREATE` and reclaimed after the message loop exits.
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_CLIPCHILDREN,
            crate::raw::CW_USEDEFAULT,
            crate::raw::CW_USEDEFAULT,
            config.width,
            config.height,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            h_instance,
            state_ptr.cast::<c_void>(),
        )
    };

    if hwnd.is_null() {
        // SAFETY: `CreateWindowExW` failed before handing ownership to the loop, so drop `state_ptr`.
        unsafe {
            drop(Box::from_raw(state_ptr));
        }
        return Err("CreateWindowExW failed".to_string());
    }

    // SAFETY: `hwnd` was just created successfully.
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
    }

    let mut msg: MSG = unsafe {
        // SAFETY: `MSG` is a plain C struct initialized immediately by `GetMessageW`.
        std::mem::zeroed()
    };

    loop {
        // SAFETY: Standard Win32 message pump on the window thread.
        let ret = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
        if ret <= 0 {
            break;
        }
        // SAFETY: `msg` was populated by `GetMessageW`.
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    // SAFETY: Message loop has exited and `WM_NCDESTROY` cleared `GWLP_USERDATA`; reclaim `state_ptr`.
    unsafe {
        drop(Box::from_raw(state_ptr));
    }

    Ok(())
}

unsafe fn show_tray_popup<H: WindowHandler>(hwnd: HWND, inner_ref: &RefCell<WindowInner<H>>) {
    let items = match inner_ref.try_borrow() {
        Ok(guard) => guard.handler.tray_menu_items(),
        Err(_) => return,
    };
    if items.is_empty() {
        return;
    }

    // SAFETY: Creates a popup menu destroyed before returning.
    let hmenu = unsafe { CreatePopupMenu() };
    if hmenu.is_null() {
        return;
    }

    for item in &items {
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

    let mut pt = POINT::default();
    // SAFETY: Populates cursor screen coordinates.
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

    if cmd > 0
        && let Ok(mut guard) = inner_ref.try_borrow_mut()
    {
        let handle = WindowHandle { hwnd };
        guard
            .handler
            .on_event(AppEvent::TrayMenuCommand(cmd as u32), &handle);
    }
}

unsafe extern "system" fn wnd_proc<H: WindowHandler>(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = lparam as *const CREATESTRUCTW;
        if !cs.is_null() {
            // SAFETY: `lpCreateParams` is the `state_ptr` passed to `CreateWindowExW`.
            let ptr = unsafe { (*cs).lpCreateParams as isize };
            // SAFETY: Stores `state_ptr` in `GWLP_USERDATA` for subsequent messages.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr);
            }
        }
        // SAFETY: Pass `WM_NCCREATE` to `DefWindowProcW`.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }

    // SAFETY: Reads pointer stored in `WM_NCCREATE`, null until set or after `WM_NCDESTROY`.
    let raw_ptr =
        unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const RefCell<WindowInner<H>>;
    if raw_ptr.is_null() {
        // SAFETY: No user state attached yet; delegate to default procedure.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }

    // SAFETY: `raw_ptr` remains valid from `WM_NCCREATE` until after `GetMessageW` exits.
    let inner_ref = unsafe { &*raw_ptr };
    let handle = WindowHandle { hwnd };

    match msg {
        WM_CREATE => {
            if let Ok(mut inner) = inner_ref.try_borrow_mut() {
                // SAFETY: Loads default application icon for the tray icon.
                let h_icon = unsafe { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) };
                let mut nid = NOTIFYICONDATAW {
                    hWnd: hwnd,
                    uID: TRAY_ICON_ID,
                    uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                    uCallbackMessage: WM_TRAY_CALLBACK,
                    hIcon: h_icon,
                    ..Default::default()
                };
                copy_wide_fixed(&mut nid.szTip, &inner.tray_tooltip);
                // SAFETY: `nid` is initialized with valid window and callback message ID.
                let added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) };
                inner.tray_added = added != 0;

                // SAFETY: Registers periodic animation/polling UI timer.
                unsafe {
                    SetTimer(hwnd, TIMER_ID, inner.timer_ms, std::ptr::null());
                }
                inner.handler.on_event(AppEvent::Created, &handle);
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            // SAFETY: Requests repaint on resize.
            unsafe {
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = unsafe {
                // SAFETY: Populated immediately by `BeginPaint`.
                std::mem::zeroed()
            };
            // SAFETY: Paired with `EndPaint` below.
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let mut client = RECT::default();
            // SAFETY: Retrieves current client area dimensions.
            unsafe {
                GetClientRect(hwnd, &mut client);
            }
            let width = (client.right - client.left).max(1);
            let height = (client.bottom - client.top).max(1);

            // SAFETY: Off-screen backbuffer DC and bitmap for flicker-free rendering.
            let mem_dc = unsafe { CreateCompatibleDC(hdc) };
            // SAFETY: Compatible bitmap matching client dimensions.
            let mem_bmp = unsafe { CreateCompatibleBitmap(hdc, width, height) };
            if !mem_dc.is_null() && !mem_bmp.is_null() {
                // SAFETY: Selects backbuffer bitmap into `mem_dc`; restored before deletion.
                let old_bmp = unsafe { SelectObject(mem_dc, mem_bmp) };
                if let Ok(mut inner) = inner_ref.try_borrow_mut() {
                    // SAFETY: `mem_dc` is valid for the scope of `paint`.
                    let mut canvas = unsafe { Canvas::new(mem_dc, width, height) };
                    inner.handler.paint(&mut canvas);
                }
                // SAFETY: Blits completed backbuffer to window DC and cleans up GDI objects.
                unsafe {
                    BitBlt(hdc, 0, 0, width, height, mem_dc, 0, 0, SRCCOPY);
                    SelectObject(mem_dc, old_bmp);
                    DeleteObject(mem_bmp);
                    DeleteDC(mem_dc);
                }
            } else {
                if !mem_bmp.is_null() {
                    // SAFETY: Clean up partially created bitmap.
                    unsafe {
                        DeleteObject(mem_bmp);
                    }
                }
                if !mem_dc.is_null() {
                    // SAFETY: Clean up partially created DC.
                    unsafe {
                        DeleteDC(mem_dc);
                    }
                }
            }

            // SAFETY: Ends the paint cycle started by `BeginPaint`.
            unsafe {
                EndPaint(hwnd, &ps);
            }
            0
        }
        WM_LBUTTONDOWN => {
            if let Ok(mut inner) = inner_ref.try_borrow_mut() {
                inner.handler.on_event(
                    AppEvent::MouseDown {
                        x: get_x_lparam(lparam),
                        y: get_y_lparam(lparam),
                    },
                    &handle,
                );
            }
            0
        }
        WM_MOUSEMOVE => {
            if let Ok(mut inner) = inner_ref.try_borrow_mut() {
                inner.handler.on_event(
                    AppEvent::MouseMove {
                        x: get_x_lparam(lparam),
                        y: get_y_lparam(lparam),
                    },
                    &handle,
                );
            }
            0
        }
        WM_TIMER => {
            if let Ok(mut inner) = inner_ref.try_borrow_mut() {
                inner.handler.on_event(AppEvent::Timer, &handle);
            }
            0
        }
        WM_TRAY_CALLBACK => {
            let mouse_msg = (lparam as usize & 0xFFFF) as UINT;
            if mouse_msg == WM_LBUTTONUP {
                if let Ok(mut inner) = inner_ref.try_borrow_mut() {
                    inner.handler.on_event(AppEvent::TrayLeftClick, &handle);
                }
            } else if mouse_msg == WM_RBUTTONUP {
                if let Ok(mut inner) = inner_ref.try_borrow_mut() {
                    inner.handler.on_event(AppEvent::TrayRightClick, &handle);
                }
                // SAFETY: `hwnd` and `inner_ref` are valid on the UI thread.
                unsafe {
                    show_tray_popup(hwnd, inner_ref);
                }
            }
            0
        }
        WM_CLOSE => {
            if let Ok(mut inner) = inner_ref.try_borrow_mut() {
                inner.handler.on_event(AppEvent::CloseRequested, &handle);
            }
            0
        }
        WM_DESTROY => {
            if let Ok(mut inner) = inner_ref.try_borrow_mut()
                && inner.tray_added
            {
                let nid = NOTIFYICONDATAW {
                    hWnd: hwnd,
                    uID: TRAY_ICON_ID,
                    ..Default::default()
                };
                // SAFETY: Removes tray icon before posting quit.
                unsafe {
                    Shell_NotifyIconW(NIM_DELETE, &nid);
                }
                inner.tray_added = false;
            }
            // SAFETY: Kills UI timer and exits message loop cleanly.
            unsafe {
                KillTimer(hwnd, TIMER_ID);
                PostQuitMessage(0);
            }
            0
        }
        WM_NCDESTROY => {
            // SAFETY: Clear pointer before `run_window` reclaims the allocation.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
            0
        }
        // SAFETY: Unhandled messages fall back to `DefWindowProcW`.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
