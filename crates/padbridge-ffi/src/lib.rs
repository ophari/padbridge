pub mod canvas;
pub mod dialog;
pub mod dinput;
mod raw;
pub mod shm;
mod tray;
pub mod window;

pub use canvas::{Canvas, Color, Rect, TextAlign};
pub use dialog::{
    copy_text_to_clipboard, foreground_process_exe_path, now_iso_timestamp,
    open_folder_in_explorer, pick_folder_dialog, pick_game_exe_dialog, scan_new_process_exe_paths,
    today_iso_date,
};
pub use dinput::{
    DI8DEVCLASS_GAMECTRL, DIEDFL_ATTACHEDONLY, DIRECTINPUT_VERSION, DISCL_BACKGROUND,
    DISCL_EXCLUSIVE, DISCL_FOREGROUND, DISCL_NONEXCLUSIVE, DeviceCapabilities, DeviceGuid,
    DirectInput8, DirectInputDevice, DirectInputEffect, DirectInputError, EnumeratedDevice,
    RawJoyState2, is_dinput8_available, scale_rumble_to_gain,
};
pub use raw::{VK_DOWN, VK_ESCAPE, VK_UP};
pub use shm::{
    HighResSleeper, SharedXInputMemory, boost_current_thread_priority, current_process_id,
    tick_count_ms,
};
pub use window::{
    AppEvent, SingleInstanceGuard, TrayMenuItem, WindowConfig, WindowHandle, WindowHandler,
    acquire_single_instance, focus_existing_window, run_window,
};

/// Attaches to the parent process's console when a GUI-subsystem binary is invoked with CLI arguments.
pub fn attach_parent_console() -> bool {
    // SAFETY: `AttachConsole(ATTACH_PARENT_PROCESS)` is a standard Win32 call that safely returns 0 if no parent console exists.
    unsafe { raw::AttachConsole(raw::ATTACH_PARENT_PROCESS) != 0 }
}
