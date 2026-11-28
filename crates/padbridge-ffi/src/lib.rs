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
pub use shm::{SharedXInputMemory, current_process_id, tick_count_ms};
pub use window::{AppEvent, TrayMenuItem, WindowConfig, WindowHandle, WindowHandler, run_window};
