use std::cell::RefCell;

use crate::canvas::Canvas;
use crate::raw::{
    BeginPaint, BitBlt, CREATESTRUCTW, CreateCompatibleBitmap, CreateCompatibleDC, DefWindowProcW,
    DeleteDC, DeleteObject, EndPaint, GWLP_USERDATA, GetClientRect, GetWindowLongPtrW, HDC, HWND,
    InvalidateRect, KillTimer, LPARAM, LRESULT, PAINTSTRUCT, PostQuitMessage, RECT, SRCCOPY,
    SelectObject, SetTimer, SetWindowLongPtrW, UINT, WM_CLOSE, WM_CREATE, WM_DESTROY,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_RBUTTONUP, WM_SIZE, WM_TIMER, WPARAM,
    get_wheel_delta_wparam, get_x_lparam, get_y_lparam,
};
use crate::tray::{WM_TRAY_CALLBACK, add_tray_icon, remove_tray_icon, show_tray_popup};
use crate::window::{AppEvent, TIMER_ID, WindowHandle, WindowHandler, WindowInner};

pub(super) unsafe extern "system" fn wnd_proc<H: WindowHandler>(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        return on_nc_create(hwnd, msg, wparam, lparam);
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
    let handle = WindowHandle::from_raw(hwnd);

    match msg {
        WM_CREATE => on_create(hwnd, inner_ref, &handle),
        WM_ERASEBKGND => 1,
        WM_SIZE => on_size(hwnd),
        WM_PAINT => on_paint(hwnd, inner_ref),
        WM_LBUTTONDOWN | WM_MOUSEMOVE => on_mouse(msg, lparam, inner_ref, &handle),
        WM_MOUSEWHEEL => dispatch_event(
            inner_ref,
            AppEvent::MouseWheel {
                delta: get_wheel_delta_wparam(wparam),
            },
            &handle,
        ),
        WM_KEYDOWN => dispatch_event(inner_ref, AppEvent::KeyDown { vk: wparam as u32 }, &handle),
        WM_TIMER => dispatch_event(inner_ref, AppEvent::Timer, &handle),
        WM_TRAY_CALLBACK => on_tray(hwnd, lparam, inner_ref, &handle),
        WM_CLOSE => dispatch_event(inner_ref, AppEvent::CloseRequested, &handle),
        WM_DESTROY => on_destroy(hwnd, inner_ref),
        WM_NCDESTROY => on_nc_destroy(hwnd),
        // SAFETY: Unhandled messages fall back to `DefWindowProcW`.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn on_nc_create(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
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
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn on_create<H: WindowHandler>(
    hwnd: HWND,
    inner_ref: &RefCell<WindowInner<H>>,
    handle: &WindowHandle,
) -> LRESULT {
    if let Ok(mut inner) = inner_ref.try_borrow_mut() {
        inner.tray_added = add_tray_icon(hwnd, &inner.tray_tooltip);
        // SAFETY: Registers periodic animation/polling UI timer.
        unsafe {
            SetTimer(hwnd, TIMER_ID, inner.timer_ms, std::ptr::null());
        }
        inner.handler.on_event(AppEvent::Created, handle);
    }
    0
}

fn on_size(hwnd: HWND) -> LRESULT {
    // SAFETY: Requests repaint on resize.
    unsafe {
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
    0
}

fn on_paint<H: WindowHandler>(hwnd: HWND, inner_ref: &RefCell<WindowInner<H>>) -> LRESULT {
    // SAFETY: Populated immediately by `BeginPaint`.
    let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
    // SAFETY: Paired with `EndPaint` below.
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    let mut client = RECT::default();
    // SAFETY: Retrieves current client area dimensions.
    unsafe {
        GetClientRect(hwnd, &mut client);
    }
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);

    paint_backbuffer(hdc, width, height, inner_ref);

    // SAFETY: Ends the paint cycle started by `BeginPaint`.
    unsafe {
        EndPaint(hwnd, &ps);
    }
    0
}

fn paint_backbuffer<H: WindowHandler>(
    hdc: HDC,
    width: i32,
    height: i32,
    inner_ref: &RefCell<WindowInner<H>>,
) {
    // SAFETY: Off-screen backbuffer DC and bitmap for flicker-free rendering.
    let mem_dc = unsafe { CreateCompatibleDC(hdc) };
    // SAFETY: Compatible bitmap matching client dimensions.
    let mem_bmp = unsafe { CreateCompatibleBitmap(hdc, width, height) };
    if mem_dc.is_null() || mem_bmp.is_null() {
        // SAFETY: Clean up any partially created GDI objects.
        unsafe {
            if !mem_bmp.is_null() {
                DeleteObject(mem_bmp);
            }
            if !mem_dc.is_null() {
                DeleteDC(mem_dc);
            }
        }
        return;
    }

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
}

fn on_mouse<H: WindowHandler>(
    msg: UINT,
    lparam: LPARAM,
    inner_ref: &RefCell<WindowInner<H>>,
    handle: &WindowHandle,
) -> LRESULT {
    let x = get_x_lparam(lparam);
    let y = get_y_lparam(lparam);
    let event = if msg == WM_LBUTTONDOWN {
        AppEvent::MouseDown { x, y }
    } else {
        AppEvent::MouseMove { x, y }
    };
    dispatch_event(inner_ref, event, handle)
}

fn on_tray<H: WindowHandler>(
    hwnd: HWND,
    lparam: LPARAM,
    inner_ref: &RefCell<WindowInner<H>>,
    handle: &WindowHandle,
) -> LRESULT {
    let mouse_msg = (lparam as usize & 0xFFFF) as UINT;
    if mouse_msg == WM_LBUTTONUP {
        return dispatch_event(inner_ref, AppEvent::TrayLeftClick, handle);
    }
    if mouse_msg == WM_RBUTTONUP {
        let _ = dispatch_event(inner_ref, AppEvent::TrayRightClick, handle);
        let items = inner_ref
            .try_borrow()
            .map(|guard| guard.handler.tray_menu_items())
            .unwrap_or_default();
        if let Some(cmd) = show_tray_popup(hwnd, &items) {
            let _ = dispatch_event(inner_ref, AppEvent::TrayMenuCommand(cmd), handle);
        }
    }
    0
}

fn on_destroy<H: WindowHandler>(hwnd: HWND, inner_ref: &RefCell<WindowInner<H>>) -> LRESULT {
    if let Ok(mut inner) = inner_ref.try_borrow_mut()
        && inner.tray_added
    {
        remove_tray_icon(hwnd);
        inner.tray_added = false;
    }
    // SAFETY: Kills UI timer and exits message loop cleanly.
    unsafe {
        KillTimer(hwnd, TIMER_ID);
        PostQuitMessage(0);
    }
    0
}

fn on_nc_destroy(hwnd: HWND) -> LRESULT {
    // SAFETY: Clear pointer before `run_window` reclaims the allocation.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
    }
    0
}

fn dispatch_event<H: WindowHandler>(
    inner_ref: &RefCell<WindowInner<H>>,
    event: AppEvent,
    handle: &WindowHandle,
) -> LRESULT {
    if let Ok(mut inner) = inner_ref.try_borrow_mut() {
        inner.handler.on_event(event, handle);
    }
    0
}
