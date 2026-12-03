use std::collections::HashSet;
use std::path::PathBuf;

use padbridge_core::game::GameEntry;
use padbridge_core::mapping::MappingProfile;
use padbridge_core::state::{DeviceInfo, RawInputState};
use padbridge_ffi::is_dinput8_available;
use padbridge_input::PollRate;
use padbridge_xinput::XInputGamepad;

use crate::installer::DiscoveredGame;
use crate::mapper::MapperTelemetry;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ScreenTab {
    Devices,
    Calibrate,
    Mapping,
    Games,
}

impl ScreenTab {
    /// Only primary tabs are rendered in the top tab bar (`Calibrate` and `Mapping` are
    /// secondary repair screens opened from inside the repair flow, not from the tab bar).
    pub const ALL: [Self; 2] = [Self::Devices, Self::Games];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Devices => "Controller",
            Self::Calibrate => "Fix Controller",
            Self::Mapping => "Edit Mapping",
            Self::Games => "Games",
        }
    }

    /// Reads `PADBRIDGE_START_TAB` (`devices` or `games`).
    /// Note: `calibrate`, `mapping`, and `diagnostics` are no longer supported as start tabs.
    pub fn from_env() -> Option<Self> {
        let val = std::env::var("PADBRIDGE_START_TAB").ok()?;
        Self::parse_env_tab(&val)
    }

    pub(crate) fn parse_env_tab(val: &str) -> Option<Self> {
        match val.to_ascii_lowercase().as_str() {
            "devices" => Some(Self::Devices),
            "games" => Some(Self::Games),
            _ => None,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MappingTarget {
    ButtonA,
    ButtonB,
    ButtonX,
    ButtonY,
    LeftBumper,
    RightBumper,
    Back,
    Start,
    Guide,
    LeftThumb,
    RightThumb,
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    LeftTrigger,
    RightTrigger,
    LeftStickX,
    LeftStickY,
    LeftStickUp,
    LeftStickDown,
    LeftStickLeft,
    LeftStickRight,
    RightStickX,
    RightStickY,
    RightStickUp,
    RightStickDown,
    RightStickLeft,
    RightStickRight,
}

impl MappingTarget {
    pub const TABLE_ROWS: [Self; 21] = [
        Self::ButtonA,
        Self::ButtonB,
        Self::ButtonX,
        Self::ButtonY,
        Self::LeftBumper,
        Self::RightBumper,
        Self::Back,
        Self::Start,
        Self::Guide,
        Self::LeftThumb,
        Self::RightThumb,
        Self::DpadUp,
        Self::DpadDown,
        Self::DpadLeft,
        Self::DpadRight,
        Self::LeftTrigger,
        Self::RightTrigger,
        Self::LeftStickX,
        Self::LeftStickY,
        Self::RightStickX,
        Self::RightStickY,
    ];

    pub const WIZARD_ORDER: [Self; 24] = [
        Self::ButtonA,
        Self::ButtonB,
        Self::ButtonX,
        Self::ButtonY,
        Self::LeftBumper,
        Self::RightBumper,
        Self::LeftTrigger,
        Self::RightTrigger,
        Self::Back,
        Self::Start,
        Self::LeftThumb,
        Self::RightThumb,
        Self::DpadUp,
        Self::DpadDown,
        Self::DpadLeft,
        Self::DpadRight,
        Self::LeftStickUp,
        Self::LeftStickDown,
        Self::LeftStickLeft,
        Self::LeftStickRight,
        Self::RightStickUp,
        Self::RightStickDown,
        Self::RightStickLeft,
        Self::RightStickRight,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::ButtonA => "A Button",
            Self::ButtonB => "B Button",
            Self::ButtonX => "X Button",
            Self::ButtonY => "Y Button",
            Self::LeftBumper => "LB (Left Bumper)",
            Self::RightBumper => "RB (Right Bumper)",
            Self::Back => "Back / Select",
            Self::Start => "Start",
            Self::Guide => "Guide / Home",
            Self::LeftThumb => "L3 (Left Stick Click)",
            Self::RightThumb => "R3 (Right Stick Click)",
            Self::DpadUp => "D-Pad Up",
            Self::DpadDown => "D-Pad Down",
            Self::DpadLeft => "D-Pad Left",
            Self::DpadRight => "D-Pad Right",
            Self::LeftTrigger => "LT (Left Trigger)",
            Self::RightTrigger => "RT (Right Trigger)",
            Self::LeftStickX => "Left Stick X",
            Self::LeftStickY => "Left Stick Y",
            Self::LeftStickUp => "Left Stick Up",
            Self::LeftStickDown => "Left Stick Down",
            Self::LeftStickLeft => "Left Stick Left",
            Self::LeftStickRight => "Left Stick Right",
            Self::RightStickX => "Right Stick X",
            Self::RightStickY => "Right Stick Y",
            Self::RightStickUp => "Right Stick Up",
            Self::RightStickDown => "Right Stick Down",
            Self::RightStickLeft => "Right Stick Left",
            Self::RightStickRight => "Right Stick Right",
        }
    }

    pub const fn prompt_hint(self) -> &'static str {
        match self {
            Self::LeftStickUp | Self::LeftStickY => "Push Left Stick UP",
            Self::LeftStickDown => "Push Left Stick DOWN",
            Self::LeftStickLeft => "Push Left Stick LEFT",
            Self::LeftStickRight | Self::LeftStickX => "Push Left Stick RIGHT",
            Self::RightStickUp | Self::RightStickY => "Push Right Stick UP",
            Self::RightStickDown => "Push Right Stick DOWN",
            Self::RightStickLeft => "Push Right Stick LEFT",
            Self::RightStickRight | Self::RightStickX => "Push Right Stick RIGHT",
            _ => self.label(),
        }
    }

    pub const fn is_axis_target(self) -> bool {
        matches!(
            self,
            Self::LeftStickX
                | Self::LeftStickY
                | Self::LeftStickUp
                | Self::LeftStickDown
                | Self::LeftStickLeft
                | Self::LeftStickRight
                | Self::RightStickX
                | Self::RightStickY
                | Self::RightStickUp
                | Self::RightStickDown
                | Self::RightStickLeft
                | Self::RightStickRight
        )
    }

    /// True when the requested physical direction maps to positive XInput (+32767: Up or Right).
    pub const fn expected_positive_xinput(self) -> bool {
        matches!(
            self,
            Self::LeftStickUp
                | Self::LeftStickY
                | Self::LeftStickRight
                | Self::LeftStickX
                | Self::RightStickUp
                | Self::RightStickY
                | Self::RightStickRight
                | Self::RightStickX
                | Self::LeftTrigger
                | Self::RightTrigger
        )
    }

    pub const fn is_trigger_target(self) -> bool {
        matches!(self, Self::LeftTrigger | Self::RightTrigger)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum StickParam {
    Deadzone,
    AntiDeadzone,
    Exponent,
    InvertX,
    InvertY,
}

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiAction {
    SelectTab(ScreenTab),
    HideToTray,
    RefreshDevices,
    SelectDevice(usize),
    ToggleDeviceSlot(usize),
    ToggleMapper,
    CyclePollRate,
    ZeroStickCenter,
    StartWizard,
    WizardSkip,
    WizardFinish,
    BeginCapture(MappingTarget),
    CancelCapture,
    SetMappingPage(usize),
    AdjustStick {
        left: bool,
        param: StickParam,
        delta: i32,
    },
    SaveProfile,
    ReloadProfile,
    ResetProfile,
    ToggleAutoAttach,
    DismissGamesAlert,
    RescanGames,
    AddCustomGame,
    ScrollGames(i32),
    EnableAllGames,
    DisableAllGames,
    ToggleGameByKey(String),
    ToggleGameDetails(String),
    OpenGameFolder(String),
}

#[derive(Clone, Debug)]
pub struct CaptureSession {
    pub target: MappingTarget,
    pub baseline: RawInputState,
    pub waiting_for_release: bool,
}

#[derive(Clone, Debug)]
pub struct WizardSession {
    pub step: usize,
    pub capture: CaptureSession,
}

pub struct AppState {
    pub tab: ScreenTab,
    pub dinput_available: bool,
    pub poll_rate: PollRate,
    pub mapper_running: bool,
    pub telemetry: MapperTelemetry,
    pub devices: Vec<DeviceInfo>,
    pub selected_device: usize,
    pub disabled_slots: HashSet<usize>,
    pub raw_state: RawInputState,
    pub mapped_state: XInputGamepad,
    pub profile: MappingProfile,
    pub profile_dirty: bool,
    pub mapping_page: usize,
    pub capture: Option<CaptureSession>,
    pub wizard: Option<WizardSession>,
    pub auto_attach: bool,
    pub show_games_alert: bool,
    pub discovered_games: Vec<DiscoveredGame>,
    pub installed_games: Vec<GameEntry>,
    pub expanded_games: HashSet<String>,
    pub games_scroll: usize,
    pub last_active_exe: String,
    pub profiles_dir: PathBuf,
    pub status_message: String,
}

impl AppState {
    pub fn new(profiles_dir: PathBuf, _log_path: PathBuf) -> Self {
        Self {
            tab: ScreenTab::from_env().unwrap_or(ScreenTab::Devices),
            dinput_available: is_dinput8_available(),
            poll_rate: PollRate::Hz500,
            mapper_running: false,
            telemetry: MapperTelemetry::default(),
            devices: Vec::new(),
            selected_device: 0,
            disabled_slots: HashSet::new(),
            raw_state: RawInputState::default(),
            mapped_state: XInputGamepad::default(),
            profile: MappingProfile::default_generic(),
            profile_dirty: false,
            mapping_page: 0,
            capture: None,
            wizard: None,
            auto_attach: true,
            show_games_alert: true,
            discovered_games: Vec::new(),
            installed_games: Vec::new(),
            expanded_games: HashSet::new(),
            games_scroll: 0,
            last_active_exe: String::new(),
            profiles_dir,
            status_message: "Plug in your controller".to_string(),
        }
    }

    pub fn active_target(&self) -> Option<MappingTarget> {
        self.wizard
            .as_ref()
            .map(|w| w.capture.target)
            .or_else(|| self.capture.as_ref().map(|c| c.target))
    }

    pub fn active_device_name(&self) -> &str {
        self.devices
            .get(self.selected_device)
            .map(|d| d.name.as_str())
            .unwrap_or("No controller")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_bar_contains_only_devices_and_games() {
        assert_eq!(ScreenTab::ALL, [ScreenTab::Devices, ScreenTab::Games]);
        assert_eq!(
            ScreenTab::parse_env_tab("devices"),
            Some(ScreenTab::Devices)
        );
        assert_eq!(ScreenTab::parse_env_tab("games"), Some(ScreenTab::Games));
        assert_eq!(ScreenTab::parse_env_tab("calibrate"), None);
        assert_eq!(ScreenTab::parse_env_tab("mapping"), None);
        assert_eq!(ScreenTab::parse_env_tab("diagnostics"), None);

        let state = AppState::new("profiles".into(), "padbridge.log".into());
        assert!(state.auto_attach);
    }
}
