mod proc;

use std::cell::RefCell;
use std::ffi::c_void;

use crate::canvas::Canvas;
use crate::raw::{
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DestroyWindow, DispatchMessageW,
    GetMessageW, GetModuleHandleW, HBRUSH, HICON, HINSTANCE, HWND, IDC_ARROW, IDI_APP_ICON,
    IDI_APPLICATION, IDOK, IMAGE_ICON, InvalidateRect, LR_SHARED, LoadCursorW, LoadIconW,
    LoadImageW, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_OKCANCEL, MSG, MessageBoxW,
    RegisterClassExW, SW_HIDE, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
    TranslateMessage, UINT, UpdateWindow, WNDCLASSEXW, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW,
    WS_VISIBLE, to_wide_null,
};
use crate::tray::update_tray_tooltip;
use crate::window::proc::wnd_proc;

pub use crate::tray::TrayMenuItem;

pub(super) const TIMER_ID: usize = 1;
const WINDOW_CLASS_NAME: &str = "PadBridgeWindowClass";

pub struct WindowConfig {
    pub title: String,
    pub width: i32,
    pub height: i32,
    pub tray_tooltip: String,
    pub timer_ms: u32,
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
    pub(super) const fn from_raw(hwnd: HWND) -> Self {
        Self { hwnd }
    }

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
        update_tray_tooltip(self.hwnd, tooltip);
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

pub(super) struct WindowInner<H: WindowHandler> {
    pub(super) handler: H,
    pub(super) tray_tooltip: String,
    pub(super) timer_ms: u32,
    pub(super) tray_added: bool,
}

pub fn run_window<H: WindowHandler>(config: WindowConfig, handler: H) -> Result<(), String> {
    let class_name = to_wide_null(WINDOW_CLASS_NAME);
    // SAFETY: `GetModuleHandleW(null)` returns the current executable module handle.
    let h_instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    register_window_class::<H>(&class_name, h_instance)?;

    let state = Box::new(RefCell::new(WindowInner {
        handler,
        tray_tooltip: config.tray_tooltip.clone(),
        timer_ms: config.timer_ms.max(16),
        tray_added: false,
    }));
    let state_ptr = Box::into_raw(state);

    let hwnd = match create_main_window(&class_name, &config, h_instance, state_ptr.cast()) {
        Ok(hwnd) => hwnd,
        Err(err) => {
            // SAFETY: `CreateWindowExW` failed before handing ownership to the loop, so drop `state_ptr`.
            unsafe {
                drop(Box::from_raw(state_ptr));
            }
            return Err(err);
        }
    };

    // SAFETY: `hwnd` was just created successfully.
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
    }

    run_message_pump();

    // SAFETY: Message loop has exited and `WM_NCDESTROY` cleared `GWLP_USERDATA`; reclaim `state_ptr`.
    unsafe {
        drop(Box::from_raw(state_ptr));
    }
    Ok(())
}

pub(crate) fn load_app_icon(h_instance: HINSTANCE, size: i32) -> HICON {
    // SAFETY: Loads embedded app icon resource ID 1 with `LR_SHARED`; falls back to system default.
    let icon = unsafe { LoadImageW(h_instance, IDI_APP_ICON, IMAGE_ICON, size, size, LR_SHARED) };
    if !icon.is_null() {
        return icon;
    }
    // SAFETY: Standard system fallback icon.
    unsafe { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) }
}

fn register_window_class<H: WindowHandler>(
    class_name: &[u16],
    h_instance: HINSTANCE,
) -> Result<(), String> {
    let h_icon = load_app_icon(h_instance, 48);
    let h_icon_sm = load_app_icon(h_instance, 16);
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
        hIconSm: h_icon_sm,
    };

    // SAFETY: `wc` is fully initialized with valid pointers for the duration of `RegisterClassExW`.
    if unsafe { RegisterClassExW(&wc) } == 0 {
        return Err("RegisterClassExW failed".to_string());
    }
    Ok(())
}

fn create_main_window(
    class_name: &[u16],
    config: &WindowConfig,
    h_instance: HINSTANCE,
    create_param: *mut c_void,
) -> Result<HWND, String> {
    let title = to_wide_null(&config.title);
    // SAFETY: `create_param` is passed to `WM_NCCREATE` and reclaimed after the message loop exits.
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            config.width,
            config.height,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            h_instance,
            create_param,
        )
    };
    if hwnd.is_null() {
        return Err("CreateWindowExW failed".to_string());
    }
    Ok(hwnd)
}

fn run_message_pump() {
    // SAFETY: `MSG` is a plain C struct initialized immediately by `GetMessageW`.
    let mut msg: MSG = unsafe { std::mem::zeroed() };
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
}
