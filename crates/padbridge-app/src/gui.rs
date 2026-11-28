use std::path::PathBuf;

use padbridge_core::capture::detect_physical_input;
use padbridge_core::config::{
    find_matching_profile, parse_profile_file, profile_filename_for_device, save_profile_file,
};
use padbridge_core::game::GameEntry;
use padbridge_core::games_store::load_games_list;
use padbridge_core::mapping::{MappingProfile, PhysicalSource, map_input};
use padbridge_core::pe::PeArch;
use padbridge_core::state::{DeviceStatus, RawInputState, XboxButton, XboxGamepadState};
use padbridge_ffi::{
    AppEvent, Canvas, Color, Rect, SharedXInputMemory, TextAlign, TrayMenuItem, WindowConfig,
    WindowHandle, WindowHandler, pick_folder_dialog, run_window, tick_count_ms,
};
use padbridge_input::{DirectInputManager, PollRate};
use padbridge_xinput::shm::{HEARTBEAT_STALE_MS, SHARED_MEMORY_NAME, SHARED_SLOT_COUNT};

use crate::installer::{
    DEFAULT_PROXY_DLL_NAME, default_games_list_path, find_proxy_dll, install_to_game_folder,
    uninstall_from_game_folder,
};
use crate::logger::{default_log_path, log_error, log_info};
use crate::mapper::{MapperService, MapperTelemetry};

const BG: Color = Color::new(18, 21, 28);
const SURFACE: Color = Color::new(27, 32, 43);
const CARD: Color = Color::new(34, 40, 54);
const CARD_ALT: Color = Color::new(41, 49, 66);
const BORDER: Color = Color::new(56, 66, 88);
const PRIMARY: Color = Color::new(59, 130, 246);
const PRIMARY_DARK: Color = Color::new(37, 99, 235);
const SUCCESS: Color = Color::new(34, 197, 94);
const WARNING: Color = Color::new(245, 158, 11);
const WARNING_BG: Color = Color::new(62, 46, 18);
const DANGER: Color = Color::new(239, 68, 68);
const TEXT: Color = Color::new(243, 244, 246);
const MUTED: Color = Color::new(156, 163, 175);

const TRAY_CMD_TOGGLE_MAP: u32 = 1;
const TRAY_CMD_OPEN: u32 = 2;
const TRAY_CMD_EXIT: u32 = 3;

#[derive(Copy, Clone, PartialEq, Eq)]
enum ScreenTab {
    Devices,
    Mapping,
    Test,
    Games,
    Diag,
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum MappingTarget {
    Button(XboxButton),
    LeftX,
    LeftY,
    RightX,
    RightY,
    LeftTrigger,
    RightTrigger,
    DpadPov,
}

impl MappingTarget {
    const ALL: [MappingTarget; 18] = [
        MappingTarget::Button(XboxButton::A),
        MappingTarget::Button(XboxButton::B),
        MappingTarget::Button(XboxButton::X),
        MappingTarget::Button(XboxButton::Y),
        MappingTarget::Button(XboxButton::LeftShoulder),
        MappingTarget::Button(XboxButton::RightShoulder),
        MappingTarget::Button(XboxButton::Back),
        MappingTarget::Button(XboxButton::Start),
        MappingTarget::Button(XboxButton::LeftThumb),
        MappingTarget::Button(XboxButton::RightThumb),
        MappingTarget::Button(XboxButton::Guide),
        MappingTarget::LeftX,
        MappingTarget::LeftY,
        MappingTarget::RightX,
        MappingTarget::RightY,
        MappingTarget::LeftTrigger,
        MappingTarget::RightTrigger,
        MappingTarget::DpadPov,
    ];

    fn label(self) -> &'static str {
        match self {
            MappingTarget::Button(b) => b.label(),
            MappingTarget::LeftX => "Left Stick X",
            MappingTarget::LeftY => "Left Stick Y",
            MappingTarget::RightX => "Right Stick X",
            MappingTarget::RightY => "Right Stick Y",
            MappingTarget::LeftTrigger => "Left Trigger (LT)",
            MappingTarget::RightTrigger => "Right Trigger (RT)",
            MappingTarget::DpadPov => "D-Pad (POV Hat)",
        }
    }
}

#[derive(Copy, Clone)]
enum StickParam {
    LeftDeadzone,
    LeftAntiDeadzone,
    LeftCurve,
    LeftInvertX,
    LeftInvertY,
    RightDeadzone,
    RightAntiDeadzone,
    RightCurve,
    RightInvertX,
    RightInvertY,
}

#[derive(Clone)]
struct CaptureSession {
    target: MappingTarget,
    baseline: RawInputState,
    ticks_remaining: u16,
}

#[derive(Clone)]
enum UiAction {
    SwitchTab(ScreenTab),
    HideToTray,
    SelectDevice(usize),
    ToggleMapping,
    RefreshDevices,
    CyclePollRate,
    CalibrateCenter,
    StartCapture(MappingTarget),
    AdjustStick(StickParam, i32),
    SaveProfile,
    ReloadProfile,
    ResetProfile,
    SelectGame(usize),
    InstallGame,
    UninstallGame,
}

struct PrototypeApp {
    tab: ScreenTab,
    input: DirectInputManager,
    selected_device: usize,
    mapper: Option<MapperService>,
    mapper_telemetry: MapperTelemetry,
    profiles_dir: PathBuf,
    games_list_path: PathBuf,
    active_profile_path: Option<PathBuf>,
    profile: MappingProfile,
    capturing: Option<CaptureSession>,
    latest_raw: RawInputState,
    last_mapped: XboxGamepadState,
    tick: u64,
    games: Vec<GameEntry>,
    selected_game: usize,
    status_message: String,
    hit_regions: Vec<(Rect, UiAction)>,
}

fn default_profiles_dir() -> PathBuf {
    if let Ok(cwd) = std::env::current_dir()
        && cwd.join("profiles").is_dir()
        && cwd.join("Cargo.toml").is_file()
    {
        return cwd.join("profiles");
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        return dir.join("profiles");
    }
    PathBuf::from("profiles")
}

impl PrototypeApp {
    fn new() -> Self {
        let input = DirectInputManager::new();
        let status_message = if let Some(err) = input.init_error() {
            format!("DirectInput8 initialization failed: {err}")
        } else {
            "DirectInput8 initialized — scanning controllers...".to_string()
        };
        let games_list_path = default_games_list_path();
        let games = load_games_list(&games_list_path).unwrap_or_default();
        Self {
            tab: ScreenTab::Devices,
            input,
            selected_device: 0,
            mapper: None,
            mapper_telemetry: MapperTelemetry::default(),
            profiles_dir: default_profiles_dir(),
            games_list_path,
            active_profile_path: None,
            profile: MappingProfile::default_generic(),
            capturing: None,
            latest_raw: RawInputState::default(),
            last_mapped: XboxGamepadState::default(),
            tick: 0,
            games,
            selected_game: 0,
            status_message,
            hit_regions: Vec::new(),
        }
    }

    fn load_profile_for_selected_device(&mut self) -> Option<String> {
        let dev = self.input.device_info(self.selected_device)?.clone();
        if let Some((path, loaded)) = find_matching_profile(&self.profiles_dir, &dev) {
            let rate = match loaded.poll_hz {
                125 => PollRate::Hz125,
                500 => PollRate::Hz500,
                1000 => PollRate::Hz1000,
                _ => PollRate::Hz250,
            };
            self.input.set_poll_rate(rate);
            self.input
                .set_calibration(self.selected_device, loaded.calibration);
            self.profile = loaded;
            self.active_profile_path = Some(path.clone());
            Some(format!("Loaded profile '{}'", path.display()))
        } else {
            self.profile = MappingProfile::for_device(&dev);
            let target_path = self.profiles_dir.join(profile_filename_for_device(&dev));
            self.active_profile_path = Some(target_path);
            None
        }
    }

    fn current_mapped_state(&self) -> XboxGamepadState {
        map_input(&self.latest_raw, &self.profile)
    }

    fn refresh_devices_with_status(&mut self, window: &WindowHandle, silent_if_unchanged: bool) {
        match self.input.refresh_devices(Some(window)) {
            Ok(summary) => {
                let devices = self.input.devices();
                if self.selected_device >= devices.len() && !devices.is_empty() {
                    self.selected_device = 0;
                }
                if summary.changed() || !silent_if_unchanged {
                    let loaded_note = if self.active_profile_path.is_none() || summary.added > 0 {
                        self.load_profile_for_selected_device()
                    } else {
                        None
                    };
                    let mut msg = format!(
                        "DirectInput: {} connected (+{} / reconnected {} / disconnected {}).",
                        summary.total_connected,
                        summary.added,
                        summary.reconnected,
                        summary.disconnected
                    );
                    if let Some(note) = loaded_note {
                        msg.push_str(&format!(" {note}."));
                    }
                    self.status_message = msg;
                    window.invalidate();
                }
            }
            Err(err) => {
                if !silent_if_unchanged {
                    self.status_message = format!("Device scan error: {err}");
                    window.invalidate();
                }
            }
        }
    }

    fn is_mapper_running(&self) -> bool {
        self.mapper.as_ref().is_some_and(MapperService::is_running)
    }

    fn toggle_mapping(&mut self, window: &WindowHandle) {
        if let Some(svc) = self.mapper.take() {
            svc.stop();
            self.mapper_telemetry = MapperTelemetry::default();
            self.status_message = "Mapper stopped and shared memory cleared.".to_string();
            window.set_tray_tooltip("PadBridge — Stopped");
        } else {
            let rate = self.input.poll_rate();
            match MapperService::start(self.profiles_dir.clone(), rate, Some(self.profile.clone()))
            {
                Ok(svc) => {
                    self.mapper_telemetry = svc.telemetry();
                    self.mapper = Some(svc);
                    self.status_message = format!(
                        "Mapper started at {} Hz (publishing 4 slots to shared memory).",
                        rate.hz()
                    );
                    window.set_tray_tooltip(&format!("PadBridge — Running ({} Hz)", rate.hz()));
                }
                Err(err) => {
                    self.status_message = format!("Failed to start mapper: {err}");
                }
            }
        }
    }

    fn describe_target_source(&self, target: MappingTarget) -> String {
        match target {
            MappingTarget::Button(btn) => self
                .profile
                .buttons
                .get(&btn)
                .unwrap_or(&PhysicalSource::None)
                .describe(),
            MappingTarget::LeftX => self.profile.left_x.describe(),
            MappingTarget::LeftY => self.profile.left_y.describe(),
            MappingTarget::RightX => self.profile.right_x.describe(),
            MappingTarget::RightY => self.profile.right_y.describe(),
            MappingTarget::LeftTrigger => self.profile.left_trigger.describe(),
            MappingTarget::RightTrigger => self.profile.right_trigger.describe(),
            MappingTarget::DpadPov => match self.profile.dpad_pov {
                Some(idx) => format!("POV Hat {}", idx + 1),
                None => "Unassigned".to_string(),
            },
        }
    }

    fn clear_mapping_target(&mut self, target: MappingTarget) {
        match target {
            MappingTarget::Button(btn) => {
                self.profile.buttons.insert(btn, PhysicalSource::None);
            }
            MappingTarget::LeftX => self.profile.left_x = PhysicalSource::None,
            MappingTarget::LeftY => self.profile.left_y = PhysicalSource::None,
            MappingTarget::RightX => self.profile.right_x = PhysicalSource::None,
            MappingTarget::RightY => self.profile.right_y = PhysicalSource::None,
            MappingTarget::LeftTrigger => self.profile.left_trigger = PhysicalSource::None,
            MappingTarget::RightTrigger => self.profile.right_trigger = PhysicalSource::None,
            MappingTarget::DpadPov => self.profile.dpad_pov = None,
        }
        self.capturing = None;
        self.status_message = format!("Cleared mapping for {}.", target.label());
    }

    fn try_assign_captured_source(
        &mut self,
        target: MappingTarget,
        source: PhysicalSource,
    ) -> bool {
        let compatible = match (target, source) {
            (MappingTarget::DpadPov, PhysicalSource::Pov { .. }) => true,
            (MappingTarget::DpadPov, _) => false,
            (MappingTarget::Button(_), PhysicalSource::Button(_) | PhysicalSource::Axis { .. }) => {
                true
            }
            (
                MappingTarget::LeftX
                | MappingTarget::LeftY
                | MappingTarget::RightX
                | MappingTarget::RightY
                | MappingTarget::LeftTrigger
                | MappingTarget::RightTrigger,
                PhysicalSource::Axis { .. } | PhysicalSource::Button(_),
            ) => true,
            _ => false,
        };
        if !compatible {
            return false;
        }

        // Keep 1-to-1 physical source mapping (PRD 8.2).
        self.profile.clear_source(source);
        match target {
            MappingTarget::Button(btn) => {
                self.profile.buttons.insert(btn, source);
            }
            MappingTarget::LeftX => self.profile.left_x = source,
            MappingTarget::LeftY => self.profile.left_y = source,
            MappingTarget::RightX => self.profile.right_x = source,
            MappingTarget::RightY => self.profile.right_y = source,
            MappingTarget::LeftTrigger => self.profile.left_trigger = source,
            MappingTarget::RightTrigger => self.profile.right_trigger = source,
            MappingTarget::DpadPov => {
                if let PhysicalSource::Pov { index } = source {
                    self.profile.dpad_pov = Some(index);
                }
            }
        }

        self.capturing = None;
        self.status_message = format!("Mapped {} -> {}.", source.describe(), target.label());
        true
    }

    fn adjust_stick_param(&mut self, param: StickParam, delta: i32) {
        let step = delta as f32 * 0.05;
        match param {
            StickParam::LeftDeadzone => {
                self.profile.left_stick.deadzone =
                    (self.profile.left_stick.deadzone + step).clamp(0.0, 0.50);
            }
            StickParam::LeftAntiDeadzone => {
                self.profile.left_stick.anti_deadzone =
                    (self.profile.left_stick.anti_deadzone + step).clamp(0.0, 0.50);
            }
            StickParam::LeftCurve => {
                let cstep = delta as f32 * 0.25;
                self.profile.left_stick.curve =
                    (self.profile.left_stick.curve + cstep).clamp(1.0, 3.0);
            }
            StickParam::LeftInvertX => {
                self.profile.left_stick.invert_x = !self.profile.left_stick.invert_x;
            }
            StickParam::LeftInvertY => {
                self.profile.left_stick.invert_y = !self.profile.left_stick.invert_y;
            }
            StickParam::RightDeadzone => {
                self.profile.right_stick.deadzone =
                    (self.profile.right_stick.deadzone + step).clamp(0.0, 0.50);
            }
            StickParam::RightAntiDeadzone => {
                self.profile.right_stick.anti_deadzone =
                    (self.profile.right_stick.anti_deadzone + step).clamp(0.0, 0.50);
            }
            StickParam::RightCurve => {
                let cstep = delta as f32 * 0.25;
                self.profile.right_stick.curve =
                    (self.profile.right_stick.curve + cstep).clamp(1.0, 3.0);
            }
            StickParam::RightInvertX => {
                self.profile.right_stick.invert_x = !self.profile.right_stick.invert_x;
            }
            StickParam::RightInvertY => {
                self.profile.right_stick.invert_y = !self.profile.right_stick.invert_y;
            }
        }
        self.status_message = "Updated stick tuning (click Save Profile to persist).".to_string();
    }

    fn handle_action(&mut self, action: UiAction, window: &WindowHandle) {
        match action {
            UiAction::SwitchTab(tab) => {
                self.tab = tab;
                self.capturing = None;
                window.invalidate();
            }
            UiAction::HideToTray => {
                self.status_message = "Window hidden to tray.".to_string();
                window.hide();
            }
            UiAction::SelectDevice(idx) => {
                if idx < self.input.devices().len() {
                    self.selected_device = idx;
                    let name = self.input.devices()[idx].name.clone();
                    let note = self.load_profile_for_selected_device();
                    self.status_message = match note {
                        Some(n) => format!("Selected '{name}'. {n}."),
                        None => format!("Selected '{name}' (new default profile)."),
                    };
                }
                window.invalidate();
            }
            UiAction::ToggleMapping => {
                self.toggle_mapping(window);
                window.invalidate();
            }
            UiAction::RefreshDevices => {
                self.refresh_devices_with_status(window, false);
            }
            UiAction::CyclePollRate => {
                let next = self.input.poll_rate().next();
                self.input.set_poll_rate(next);
                self.profile.poll_hz = next.hz();
                if let Some(svc) = &self.mapper {
                    svc.update_poll_rate(next);
                    window.set_tray_tooltip(&format!("PadBridge — Running ({} Hz)", next.hz()));
                }
                self.status_message = format!("Polling rate set to {} Hz.", next.hz());
                window.invalidate();
            }
            UiAction::CalibrateCenter => {
                if self.input.calibrate_center(self.selected_device) {
                    self.latest_raw = self.input.poll_device(self.selected_device, Some(window));
                    self.status_message =
                        "Captured current axis position as center (FR-IN-7).".to_string();
                } else {
                    self.status_message = "No controller selected to calibrate.".to_string();
                }
                window.invalidate();
            }
            UiAction::StartCapture(target) => {
                if let Some(session) = &self.capturing
                    && session.target == target
                {
                    self.clear_mapping_target(target);
                } else {
                    self.latest_raw = self.input.poll_device(self.selected_device, Some(window));
                    self.capturing = Some(CaptureSession {
                        target,
                        baseline: self.latest_raw.clone(),
                        ticks_remaining: 300,
                    });
                    self.status_message = format!(
                        "Press physical control for '{}' (click row again to clear)...",
                        target.label()
                    );
                }
                window.invalidate();
            }
            UiAction::AdjustStick(param, delta) => {
                self.adjust_stick_param(param, delta);
                window.invalidate();
            }
            UiAction::SaveProfile => {
                if let Some(dev) = self.input.device_info(self.selected_device).cloned() {
                    self.profile.device_name = dev.name.clone();
                    self.profile.device_vid = dev.vid;
                    self.profile.device_pid = dev.pid;
                    self.profile.device_guid = dev.guid.clone();
                    if let Some(cal) = self.input.calibration(self.selected_device) {
                        self.profile.calibration = cal;
                    }
                    let path = self.active_profile_path.clone().unwrap_or_else(|| {
                        self.profiles_dir.join(profile_filename_for_device(&dev))
                    });
                    match save_profile_file(&path, &self.profile) {
                        Ok(()) => {
                            self.active_profile_path = Some(path.clone());
                            if let Some(svc) = &self.mapper {
                                svc.update_profile(self.profile.clone());
                            }
                            self.status_message = format!("Saved profile to '{}'.", path.display());
                        }
                        Err(err) => {
                            self.status_message = format!("Save failed: {err}");
                        }
                    }
                } else {
                    let path = self.profiles_dir.join("default.padbridge");
                    match save_profile_file(&path, &self.profile) {
                        Ok(()) => {
                            self.active_profile_path = Some(path.clone());
                            if let Some(svc) = &self.mapper {
                                svc.update_profile(self.profile.clone());
                            }
                            self.status_message = format!("Saved profile to '{}'.", path.display());
                        }
                        Err(err) => {
                            self.status_message = format!("Save failed: {err}");
                        }
                    }
                }
                window.invalidate();
            }
            UiAction::ReloadProfile => {
                if let Some(path) = &self.active_profile_path {
                    match parse_profile_file(path) {
                        Ok(loaded) => {
                            let rate = match loaded.poll_hz {
                                125 => PollRate::Hz125,
                                500 => PollRate::Hz500,
                                1000 => PollRate::Hz1000,
                                _ => PollRate::Hz250,
                            };
                            self.input.set_poll_rate(rate);
                            self.input
                                .set_calibration(self.selected_device, loaded.calibration);
                            self.profile = loaded;
                            self.capturing = None;
                            self.status_message =
                                format!("Reloaded profile from '{}'.", path.display());
                        }
                        Err(err) => {
                            self.status_message = format!("Config error: {err}");
                        }
                    }
                } else {
                    self.status_message = "No saved profile file yet to reload.".to_string();
                }
                window.invalidate();
            }
            UiAction::ResetProfile => {
                self.profile = match self.input.device_info(self.selected_device) {
                    Some(dev) => MappingProfile::for_device(dev),
                    None => MappingProfile::default_generic(),
                };
                self.capturing = None;
                self.status_message = "Profile reset to generic defaults.".to_string();
                window.invalidate();
            }
            UiAction::SelectGame(idx) => {
                if idx < self.games.len() {
                    self.selected_game = idx;
                }
                window.invalidate();
            }
            UiAction::InstallGame => {
                let confirmed = window.confirm_warning(
                    "PadBridge — Per-Game Proxy Warning",
                    "IMPORTANT LIMITATIONS (PRD 6.2):\n\n\
                     - UWP / Game Pass / Microsoft Store games are NOT supported.\n\
                     - Installs per-game xinput1_3.dll + padbridge.padbridge into the game folder.\n\
                     - Online anti-cheat may flag extra DLLs. PadBridge never claims ban safety.\n\n\
                     Select the game folder next?",
                );
                if confirmed {
                    if let Some(folder) =
                        pick_folder_dialog(window, "Select Game Folder (where the game .exe is)")
                    {
                        match install_to_game_folder(
                            &folder,
                            DEFAULT_PROXY_DLL_NAME,
                            &self.profile,
                            &self.games_list_path,
                        ) {
                            Ok(entry) => {
                                log_info(&format!(
                                    "Installed {} ({}) to {}",
                                    entry.dll_name, entry.arch, entry.folder_path
                                ));
                                self.games = load_games_list(&self.games_list_path)
                                    .unwrap_or_else(|_| vec![entry.clone()]);
                                self.selected_game = self.games.len().saturating_sub(1);
                                self.status_message = format!(
                                    "Installed {} ({}) into '{}'.",
                                    entry.dll_name, entry.arch, entry.name
                                );
                            }
                            Err(err) => {
                                log_error(&format!("Game install failed: {err}"));
                                self.status_message = format!("Install failed: {err}");
                                window.show_info("PadBridge — Install Failed", &err);
                            }
                        }
                    } else {
                        self.status_message = "Game folder selection cancelled.".to_string();
                    }
                } else {
                    self.status_message = "Game installation cancelled.".to_string();
                }
                window.invalidate();
            }
            UiAction::UninstallGame => {
                if let Some(entry) = self.games.get(self.selected_game).cloned() {
                    match uninstall_from_game_folder(&entry, &self.games_list_path) {
                        Ok(count) => {
                            log_info(&format!(
                                "Uninstalled {} file(s) from {}",
                                count, entry.folder_path
                            ));
                            self.games = load_games_list(&self.games_list_path).unwrap_or_default();
                            if self.selected_game >= self.games.len() && !self.games.is_empty() {
                                self.selected_game = self.games.len() - 1;
                            }
                            self.status_message = format!(
                                "Uninstalled PadBridge ({count} file(s)) from '{}'.",
                                entry.name
                            );
                        }
                        Err(err) => {
                            log_error(&format!("Game uninstall failed: {err}"));
                            self.status_message = format!("Uninstall failed: {err}");
                        }
                    }
                }
                window.invalidate();
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_button(
        &mut self,
        canvas: &mut Canvas<'_>,
        rect: Rect,
        label: &str,
        fill: Color,
        border: Color,
        text_color: Color,
        action: UiAction,
    ) {
        canvas.draw_round_rect(rect, 8, Some(fill), Some((border, 1)));
        canvas.draw_text(rect, label, 13, true, text_color, TextAlign::Center);
        self.hit_regions.push((rect, action));
    }

    fn paint_top_bar(&mut self, canvas: &mut Canvas<'_>, width: i32) {
        canvas.fill_rect(Rect::new(0, 0, width, 56), SURFACE);
        canvas.draw_line(0, 56, width, 56, BORDER, 1);

        canvas.draw_text(
            Rect::new(18, 8, 120, 40),
            "PadBridge",
            20,
            true,
            TEXT,
            TextAlign::Left,
        );

        let badge = Rect::new(132, 16, 102, 24);
        if self.input.init_error().is_none() && self.input.is_dinput8_available() {
            canvas.draw_round_rect(badge, 6, Some(Color::new(20, 56, 36)), Some((SUCCESS, 1)));
            canvas.draw_text(badge, "LIVE INPUT", 11, true, SUCCESS, TextAlign::Center);
        } else {
            canvas.draw_round_rect(badge, 6, Some(Color::new(66, 26, 26)), Some((DANGER, 1)));
            canvas.draw_text(badge, "NO DINPUT8", 11, true, DANGER, TextAlign::Center);
        }

        let tabs = [
            (ScreenTab::Devices, "Devices"),
            (ScreenTab::Mapping, "Mapping"),
            (ScreenTab::Test, "Test"),
            (ScreenTab::Games, "Games"),
            (ScreenTab::Diag, "Diag"),
        ];

        let mut x = 250;
        for (tab, label) in tabs {
            let active = self.tab == tab;
            let rect = Rect::new(x, 12, 92, 32);
            let fill = if active { PRIMARY } else { CARD };
            let border = if active { PRIMARY } else { BORDER };
            self.draw_button(
                canvas,
                rect,
                label,
                fill,
                border,
                TEXT,
                UiAction::SwitchTab(tab),
            );
            x += 102;
        }

        let tray_rect = Rect::new(width - 134, 12, 116, 32);
        self.draw_button(
            canvas,
            tray_rect,
            "Hide to Tray",
            CARD_ALT,
            BORDER,
            TEXT,
            UiAction::HideToTray,
        );
    }

    fn paint_status_bar(&self, canvas: &mut Canvas<'_>, width: i32, height: i32) {
        let y = height - 34;
        canvas.fill_rect(Rect::new(0, y, width, 34), SURFACE);
        canvas.draw_line(0, y, width, y, BORDER, 1);

        let running = self.is_mapper_running();
        let status_dot = if running { SUCCESS } else { MUTED };
        canvas.draw_ellipse(Rect::new(16, y + 12, 10, 10), Some(status_dot), None);

        let state_label = if running {
            format!(
                "Mapper: {} Hz ({}/4)",
                self.mapper_telemetry.poll_hz, self.mapper_telemetry.active_slots
            )
        } else {
            "Mapper: Stopped".to_string()
        };
        canvas.draw_text(
            Rect::new(34, y, 190, 34),
            &state_label,
            12,
            true,
            TEXT,
            TextAlign::Left,
        );

        canvas.draw_text(
            Rect::new(230, y, width - 246, 34),
            &self.status_message,
            12,
            false,
            MUTED,
            TextAlign::Left,
        );
    }

    fn paint_devices_screen(&mut self, canvas: &mut Canvas<'_>, width: i32) {
        canvas.draw_text(
            Rect::new(24, 74, width - 48, 28),
            "DirectInput Controllers",
            18,
            true,
            TEXT,
            TextAlign::Left,
        );
        canvas.draw_text(
            Rect::new(24, 102, width - 48, 22),
            "Live controllers from dinput8.dll (DISCL_NONEXCLUSIVE | DISCL_FOREGROUND). Hotplug updates automatically.",
            13,
            false,
            MUTED,
            TextAlign::Left,
        );

        let devices = self.input.devices();
        let mut y = 140;
        if devices.is_empty() {
            let empty = Rect::new(24, y, width - 48, 86);
            canvas.draw_round_rect(empty, 10, Some(CARD), Some((BORDER, 1)));
            canvas.draw_text(
                Rect::new(42, y + 18, width - 84, 24),
                "No DirectInput game controllers detected.",
                15,
                true,
                TEXT,
                TextAlign::Left,
            );
            canvas.draw_text(
                Rect::new(42, y + 46, width - 84, 20),
                "Plug in a controller and wait 1 second or click Refresh Devices.",
                13,
                false,
                MUTED,
                TextAlign::Left,
            );
            y += 98;
        }
        for (idx, dev) in devices.iter().enumerate() {
            let selected = idx == self.selected_device;
            let card = Rect::new(24, y, width - 48, 86);
            let fill = if selected { CARD_ALT } else { CARD };
            let border = if selected { PRIMARY } else { BORDER };
            canvas.draw_round_rect(
                card,
                10,
                Some(fill),
                Some((border, if selected { 2 } else { 1 })),
            );
            self.hit_regions.push((card, UiAction::SelectDevice(idx)));

            canvas.draw_text(
                Rect::new(42, y + 12, 460, 26),
                &dev.name,
                16,
                true,
                TEXT,
                TextAlign::Left,
            );

            let meta = format!(
                "VID: {:04X}   PID: {:04X}   |   {} buttons, {} axes, {} POV   |   Force Feedback: {}",
                dev.vid,
                dev.pid,
                dev.button_count,
                dev.axis_count,
                dev.pov_count,
                if dev.supports_ff { "Supported" } else { "No" }
            );
            canvas.draw_text(
                Rect::new(42, y + 40, width - 250, 22),
                &meta,
                13,
                false,
                MUTED,
                TextAlign::Left,
            );
            canvas.draw_text(
                Rect::new(42, y + 60, width - 250, 18),
                &format!("GUID: {}", dev.guid),
                11,
                false,
                MUTED,
                TextAlign::Left,
            );

            let connected = dev.status == DeviceStatus::Connected;
            let pill = Rect::new(width - 178, y + 26, 130, 32);
            let pill_bg = if connected {
                Color::new(20, 56, 36)
            } else {
                Color::new(66, 26, 26)
            };
            let pill_fg = if connected { SUCCESS } else { DANGER };
            canvas.draw_round_rect(pill, 16, Some(pill_bg), Some((pill_fg, 1)));
            canvas.draw_text(
                pill,
                dev.status.label(),
                12,
                true,
                pill_fg,
                TextAlign::Center,
            );

            y += 98;
        }

        let btn_y = y + 18;
        let running = self.is_mapper_running();
        let map_label = if running {
            "Stop Mapping"
        } else {
            "Start Mapping"
        };
        let map_color = if running { DANGER } else { PRIMARY };
        self.draw_button(
            canvas,
            Rect::new(24, btn_y, 170, 40),
            map_label,
            map_color,
            map_color,
            TEXT,
            UiAction::ToggleMapping,
        );

        self.draw_button(
            canvas,
            Rect::new(208, btn_y, 145, 40),
            "Refresh Devices",
            CARD_ALT,
            BORDER,
            TEXT,
            UiAction::RefreshDevices,
        );

        let rate_label = format!("Poll: {} Hz", self.input.poll_rate().hz());
        self.draw_button(
            canvas,
            Rect::new(367, btn_y, 130, 40),
            &rate_label,
            CARD_ALT,
            BORDER,
            TEXT,
            UiAction::CyclePollRate,
        );

        self.draw_button(
            canvas,
            Rect::new(511, btn_y, 155, 40),
            "Calibrate Center",
            CARD_ALT,
            BORDER,
            TEXT,
            UiAction::CalibrateCenter,
        );

        self.draw_button(
            canvas,
            Rect::new(680, btn_y, 175, 40),
            "Open Live Test Screen",
            SURFACE,
            PRIMARY,
            TEXT,
            UiAction::SwitchTab(ScreenTab::Test),
        );
    }

    fn paint_mapping_screen(&mut self, canvas: &mut Canvas<'_>, width: i32, height: i32) {
        let dev_name = self
            .input
            .device_info(self.selected_device)
            .map(|d| d.name.as_str())
            .unwrap_or("None");

        canvas.draw_text(
            Rect::new(24, 72, width - 48, 26),
            &format!("Xbox 360 Mapping — {dev_name}"),
            18,
            true,
            TEXT,
            TextAlign::Left,
        );
        canvas.draw_text(
            Rect::new(24, 98, width - 48, 20),
            "Click any target row then press a physical button/axis/POV to map it (click again to clear).",
            12,
            false,
            MUTED,
            TextAlign::Left,
        );

        let left_w = 500;
        let table_rect = Rect::new(24, 128, left_w, height - 180);
        canvas.draw_round_rect(table_rect, 10, Some(CARD), Some((BORDER, 1)));

        canvas.draw_text(
            Rect::new(38, 134, 210, 22),
            "Xbox 360 Target",
            12,
            true,
            MUTED,
            TextAlign::Left,
        );
        canvas.draw_text(
            Rect::new(260, 134, 240, 22),
            "Physical Source (Click to Capture)",
            12,
            true,
            MUTED,
            TextAlign::Left,
        );
        canvas.draw_line(24, 158, 24 + left_w, 158, BORDER, 1);

        let mut row_y = 162;
        let row_h = 24;
        for (idx, &target) in MappingTarget::ALL.iter().enumerate() {
            let row_rect = Rect::new(30, row_y, left_w - 12, row_h);
            let is_capturing = matches!(&self.capturing, Some(s) if s.target == target);
            let row_bg = if is_capturing {
                WARNING_BG
            } else if idx % 2 == 0 {
                CARD
            } else {
                SURFACE
            };
            canvas.fill_rect(row_rect, row_bg);
            self.hit_regions
                .push((row_rect, UiAction::StartCapture(target)));

            canvas.draw_text(
                Rect::new(40, row_y, 205, row_h),
                target.label(),
                12,
                true,
                TEXT,
                TextAlign::Left,
            );

            let src_text = if is_capturing {
                "Press physical input... (click to clear)".to_string()
            } else {
                self.describe_target_source(target)
            };
            let src_color = if is_capturing { WARNING } else { MUTED };
            canvas.draw_text(
                Rect::new(258, row_y, 250, row_h),
                &src_text,
                12,
                is_capturing,
                src_color,
                TextAlign::Left,
            );
            row_y += row_h;
        }

        // Right column: stick settings + profile actions
        let right_x = 24 + left_w + 18;
        let right_w = width - right_x - 24;

        self.paint_stick_panel(
            canvas,
            Rect::new(right_x, 128, right_w, 178),
            "Left Stick Settings",
            self.profile.left_stick.deadzone,
            self.profile.left_stick.anti_deadzone,
            self.profile.left_stick.curve,
            self.profile.left_stick.invert_x,
            self.profile.left_stick.invert_y,
            [
                StickParam::LeftDeadzone,
                StickParam::LeftAntiDeadzone,
                StickParam::LeftCurve,
                StickParam::LeftInvertX,
                StickParam::LeftInvertY,
            ],
        );

        self.paint_stick_panel(
            canvas,
            Rect::new(right_x, 318, right_w, 178),
            "Right Stick Settings",
            self.profile.right_stick.deadzone,
            self.profile.right_stick.anti_deadzone,
            self.profile.right_stick.curve,
            self.profile.right_stick.invert_x,
            self.profile.right_stick.invert_y,
            [
                StickParam::RightDeadzone,
                StickParam::RightAntiDeadzone,
                StickParam::RightCurve,
                StickParam::RightInvertX,
                StickParam::RightInvertY,
            ],
        );

        let btn_y = 510;
        let third_w = (right_w - 20) / 3;
        self.draw_button(
            canvas,
            Rect::new(right_x, btn_y, third_w, 38),
            "Save Profile",
            PRIMARY,
            PRIMARY_DARK,
            TEXT,
            UiAction::SaveProfile,
        );
        self.draw_button(
            canvas,
            Rect::new(right_x + third_w + 10, btn_y, third_w, 38),
            "Reload",
            CARD_ALT,
            BORDER,
            TEXT,
            UiAction::ReloadProfile,
        );
        self.draw_button(
            canvas,
            Rect::new(right_x + (third_w + 10) * 2, btn_y, third_w, 38),
            "Reset",
            CARD_ALT,
            BORDER,
            TEXT,
            UiAction::ResetProfile,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_stick_panel(
        &mut self,
        canvas: &mut Canvas<'_>,
        panel: Rect,
        title: &str,
        deadzone: f32,
        anti_deadzone: f32,
        curve: f32,
        invert_x: bool,
        invert_y: bool,
        params: [StickParam; 5],
    ) {
        canvas.draw_round_rect(panel, 10, Some(CARD), Some((BORDER, 1)));
        canvas.draw_text(
            Rect::new(panel.x + 14, panel.y + 10, panel.w - 28, 22),
            title,
            14,
            true,
            TEXT,
            TextAlign::Left,
        );

        let rows = [
            (format!("Deadzone: {:.0}%", deadzone * 100.0), params[0]),
            (
                format!("Anti-Deadzone: {:.0}%", anti_deadzone * 100.0),
                params[1],
            ),
            (format!("Curve Exponent: {:.2}", curve), params[2]),
        ];

        let mut y = panel.y + 40;
        for (label, param) in rows {
            canvas.draw_text(
                Rect::new(panel.x + 14, y, panel.w - 108, 26),
                &label,
                13,
                false,
                TEXT,
                TextAlign::Left,
            );
            self.draw_button(
                canvas,
                Rect::new(panel.x + panel.w - 88, y + 1, 32, 24),
                "-",
                CARD_ALT,
                BORDER,
                TEXT,
                UiAction::AdjustStick(param, -1),
            );
            self.draw_button(
                canvas,
                Rect::new(panel.x + panel.w - 50, y + 1, 32, 24),
                "+",
                CARD_ALT,
                BORDER,
                TEXT,
                UiAction::AdjustStick(param, 1),
            );
            y += 32;
        }

        let inv_y = panel.y + 138;
        let half_w = (panel.w - 40) / 2;
        self.draw_button(
            canvas,
            Rect::new(panel.x + 14, inv_y, half_w, 28),
            if invert_x {
                "Invert X: ON"
            } else {
                "Invert X: OFF"
            },
            if invert_x { PRIMARY } else { SURFACE },
            BORDER,
            TEXT,
            UiAction::AdjustStick(params[3], 0),
        );
        self.draw_button(
            canvas,
            Rect::new(panel.x + 26 + half_w, inv_y, half_w, 28),
            if invert_y {
                "Invert Y: ON"
            } else {
                "Invert Y: OFF"
            },
            if invert_y { PRIMARY } else { SURFACE },
            BORDER,
            TEXT,
            UiAction::AdjustStick(params[4], 0),
        );
    }

    fn paint_test_screen(&mut self, canvas: &mut Canvas<'_>, width: i32) {
        let state = self.current_mapped_state();
        let active_label = self
            .input
            .device_info(self.selected_device)
            .map(|d| format!("{} ({})", d.name, d.status.label()))
            .unwrap_or_else(|| "No Controller".to_string());

        canvas.draw_text(
            Rect::new(24, 72, 540, 28),
            "Live Xbox 360 Output Test (DirectInput)",
            18,
            true,
            TEXT,
            TextAlign::Left,
        );
        canvas.draw_text(
            Rect::new(24, 100, 680, 20),
            &format!(
                "Device: {}  |  Profile: {}  |  {} Hz",
                active_label,
                self.profile.name,
                self.input.poll_rate().hz()
            ),
            12,
            false,
            MUTED,
            TextAlign::Left,
        );

        self.draw_button(
            canvas,
            Rect::new(width - 170, 76, 146, 34),
            "Calibrate Center",
            CARD_ALT,
            BORDER,
            TEXT,
            UiAction::CalibrateCenter,
        );

        // Triggers (LT / RT)
        self.paint_trigger_bar(
            canvas,
            Rect::new(140, 140, 220, 36),
            "LT",
            state.left_trigger,
        );
        self.paint_trigger_bar(
            canvas,
            Rect::new(width - 360, 140, 220, 36),
            "RT",
            state.right_trigger,
        );

        // Bumpers (LB / RB)
        self.paint_pill_indicator(
            canvas,
            Rect::new(140, 186, 140, 28),
            "LB",
            state.is_pressed(XboxButton::LeftShoulder),
            PRIMARY,
        );
        self.paint_pill_indicator(
            canvas,
            Rect::new(width - 280, 186, 140, 28),
            "RB",
            state.is_pressed(XboxButton::RightShoulder),
            PRIMARY,
        );

        // Controller main shell
        let shell = Rect::new(130, 224, width - 260, 300);
        canvas.draw_round_rect(shell, 42, Some(CARD), Some((BORDER, 2)));

        // Left Stick
        self.paint_stick_visual(
            canvas,
            shell.x + 125,
            shell.y + 92,
            48,
            state.thumb_lx,
            state.thumb_ly,
            state.is_pressed(XboxButton::LeftThumb),
            "Left Stick",
        );

        // D-Pad (8-way highlight)
        self.paint_dpad_visual(canvas, shell.x + 245, shell.y + 195, &state);

        // Center buttons: Back / Guide / Start
        self.paint_pill_indicator(
            canvas,
            Rect::new(shell.x + shell.w / 2 - 96, shell.y + 84, 54, 24),
            "BACK",
            state.is_pressed(XboxButton::Back),
            PRIMARY,
        );
        let guide_active = state.is_pressed(XboxButton::Guide);
        canvas.draw_ellipse(
            Rect::new(shell.x + shell.w / 2 - 22, shell.y + 72, 44, 44),
            Some(if guide_active { SUCCESS } else { SURFACE }),
            Some((if guide_active { SUCCESS } else { BORDER }, 2)),
        );
        canvas.draw_text(
            Rect::new(shell.x + shell.w / 2 - 22, shell.y + 72, 44, 44),
            "XBOX",
            10,
            true,
            TEXT,
            TextAlign::Center,
        );
        self.paint_pill_indicator(
            canvas,
            Rect::new(shell.x + shell.w / 2 + 42, shell.y + 84, 54, 24),
            "START",
            state.is_pressed(XboxButton::Start),
            PRIMARY,
        );

        // Right Stick
        self.paint_stick_visual(
            canvas,
            shell.x + shell.w - 245,
            shell.y + 195,
            48,
            state.thumb_rx,
            state.thumb_ry,
            state.is_pressed(XboxButton::RightThumb),
            "Right Stick",
        );

        // Face Buttons (A/B/X/Y)
        let fx = shell.x + shell.w - 135;
        let fy = shell.y + 94;
        self.paint_face_button(
            canvas,
            fx,
            fy - 34,
            "Y",
            Color::new(234, 179, 8),
            state.is_pressed(XboxButton::Y),
        );
        self.paint_face_button(
            canvas,
            fx + 34,
            fy,
            "B",
            Color::new(239, 68, 68),
            state.is_pressed(XboxButton::B),
        );
        self.paint_face_button(
            canvas,
            fx - 34,
            fy,
            "X",
            Color::new(59, 130, 246),
            state.is_pressed(XboxButton::X),
        );
        self.paint_face_button(
            canvas,
            fx,
            fy + 34,
            "A",
            Color::new(34, 197, 94),
            state.is_pressed(XboxButton::A),
        );

        // Numeric telemetry strip
        let summary = Rect::new(24, 542, width - 48, 58);
        canvas.draw_round_rect(summary, 10, Some(SURFACE), Some((BORDER, 1)));
        let line1 = format!(
            "Buttons Bitmask: 0x{:04X}   |   LT: {:>3}/255   |   RT: {:>3}/255",
            state.buttons, state.left_trigger, state.right_trigger
        );
        let line2 = format!(
            "LX: {:>6}   LY: {:>6}   |   RX: {:>6}   RY: {:>6}",
            state.thumb_lx, state.thumb_ly, state.thumb_rx, state.thumb_ry
        );
        canvas.draw_text(
            Rect::new(40, 548, width - 80, 22),
            &line1,
            13,
            true,
            TEXT,
            TextAlign::Center,
        );
        canvas.draw_text(
            Rect::new(40, 572, width - 80, 22),
            &line2,
            13,
            false,
            MUTED,
            TextAlign::Center,
        );
    }

    fn paint_trigger_bar(&self, canvas: &mut Canvas<'_>, rect: Rect, label: &str, value: u8) {
        canvas.draw_round_rect(rect, 8, Some(SURFACE), Some((BORDER, 1)));
        let fill_w = ((rect.w - 4) * value as i32) / 255;
        if fill_w > 4 {
            canvas.draw_round_rect(
                Rect::new(rect.x + 2, rect.y + 2, fill_w, rect.h - 4),
                6,
                Some(PRIMARY),
                None,
            );
        }
        canvas.draw_text(
            rect,
            &format!("{label}: {value} / 255"),
            13,
            true,
            TEXT,
            TextAlign::Center,
        );
    }

    fn paint_pill_indicator(
        &self,
        canvas: &mut Canvas<'_>,
        rect: Rect,
        label: &str,
        pressed: bool,
        active_color: Color,
    ) {
        let fill = if pressed { active_color } else { SURFACE };
        let border = if pressed { active_color } else { BORDER };
        canvas.draw_round_rect(rect, 8, Some(fill), Some((border, 1)));
        canvas.draw_text(rect, label, 11, true, TEXT, TextAlign::Center);
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_stick_visual(
        &self,
        canvas: &mut Canvas<'_>,
        cx: i32,
        cy: i32,
        radius: i32,
        x_val: i16,
        y_val: i16,
        clicked: bool,
        label: &str,
    ) {
        let well = Rect::new(cx - radius, cy - radius, radius * 2, radius * 2);
        let stroke = if clicked { PRIMARY } else { BORDER };
        canvas.draw_ellipse(
            well,
            Some(SURFACE),
            Some((stroke, if clicked { 3 } else { 2 })),
        );
        canvas.draw_line(cx - radius + 6, cy, cx + radius - 6, cy, BORDER, 1);
        canvas.draw_line(cx, cy - radius + 6, cx, cy + radius - 6, BORDER, 1);

        let travel = (radius - 13) as f32;
        let dx = ((x_val as f32) / 32768.0 * travel).round() as i32;
        let dy = (-(y_val as f32) / 32768.0 * travel).round() as i32;
        let dot_r = 12;
        let dot_color = if clicked { SUCCESS } else { PRIMARY };
        canvas.draw_ellipse(
            Rect::new(cx + dx - dot_r, cy + dy - dot_r, dot_r * 2, dot_r * 2),
            Some(dot_color),
            Some((TEXT, 1)),
        );

        canvas.draw_text(
            Rect::new(cx - 70, cy + radius + 6, 140, 18),
            &format!("{label} ({x_val}, {y_val})"),
            11,
            false,
            MUTED,
            TextAlign::Center,
        );
    }

    fn paint_dpad_visual(
        &self,
        canvas: &mut Canvas<'_>,
        cx: i32,
        cy: i32,
        state: &XboxGamepadState,
    ) {
        let arm = 22;
        let pad = 20;
        let up = state.is_pressed(XboxButton::DpadUp);
        let down = state.is_pressed(XboxButton::DpadDown);
        let left = state.is_pressed(XboxButton::DpadLeft);
        let right = state.is_pressed(XboxButton::DpadRight);

        canvas.draw_round_rect(
            Rect::new(cx - arm / 2, cy - arm / 2, arm, arm),
            4,
            Some(SURFACE),
            Some((BORDER, 1)),
        );
        self.paint_pill_indicator(
            canvas,
            Rect::new(cx - arm / 2, cy - arm / 2 - pad, arm, pad),
            "U",
            up,
            PRIMARY,
        );
        self.paint_pill_indicator(
            canvas,
            Rect::new(cx - arm / 2, cy + arm / 2, arm, pad),
            "D",
            down,
            PRIMARY,
        );
        self.paint_pill_indicator(
            canvas,
            Rect::new(cx - arm / 2 - pad, cy - arm / 2, pad, arm),
            "L",
            left,
            PRIMARY,
        );
        self.paint_pill_indicator(
            canvas,
            Rect::new(cx + arm / 2, cy - arm / 2, pad, arm),
            "R",
            right,
            PRIMARY,
        );
        canvas.draw_text(
            Rect::new(cx - 45, cy + arm / 2 + pad + 6, 90, 18),
            "D-Pad",
            11,
            false,
            MUTED,
            TextAlign::Center,
        );
    }

    fn paint_face_button(
        &self,
        canvas: &mut Canvas<'_>,
        cx: i32,
        cy: i32,
        label: &str,
        color: Color,
        pressed: bool,
    ) {
        let r = 17;
        let fill = if pressed { color } else { SURFACE };
        let text_color = if pressed { BG } else { color };
        canvas.draw_ellipse(
            Rect::new(cx - r, cy - r, r * 2, r * 2),
            Some(fill),
            Some((color, 2)),
        );
        canvas.draw_text(
            Rect::new(cx - r, cy - r, r * 2, r * 2),
            label,
            13,
            true,
            text_color,
            TextAlign::Center,
        );
    }

    fn paint_games_screen(&mut self, canvas: &mut Canvas<'_>, width: i32) {
        canvas.draw_text(
            Rect::new(24, 72, width - 48, 28),
            "Per-Game XInput DLL Proxy",
            18,
            true,
            TEXT,
            TextAlign::Left,
        );

        let warn_rect = Rect::new(24, 108, width - 48, 86);
        canvas.draw_round_rect(warn_rect, 10, Some(WARNING_BG), Some((WARNING, 1)));
        canvas.draw_text_wrapped(
            Rect::new(40, 118, width - 80, 68),
            "LIMITATIONS (PRD 6.2 & 6.3): UWP / Game Pass / Microsoft Store games are NOT supported. Proxy DLLs are installed per game folder (x86 or x64 matched to game .exe PE header). Online anti-cheat may flag extra DLLs — PadBridge never claims ban safety. If a game double-inputs, disable DirectInput in that game's settings.",
            12,
            false,
            TEXT,
            TextAlign::Left,
        );

        let games = self.games.clone();
        let mut y = 210;
        if games.is_empty() {
            let empty = Rect::new(24, y, width - 48, 68);
            canvas.draw_round_rect(empty, 10, Some(CARD), Some((BORDER, 1)));
            canvas.draw_text(
                Rect::new(42, y + 20, width - 84, 24),
                "No games installed yet. Click 'Install to Game Folder' to select a non-UWP game directory.",
                13,
                false,
                MUTED,
                TextAlign::Left,
            );
            y += 78;
        }
        for (idx, game) in games.iter().enumerate() {
            let selected = idx == self.selected_game;
            let row = Rect::new(24, y, width - 48, 68);
            let fill = if selected { CARD_ALT } else { CARD };
            let border = if selected { PRIMARY } else { BORDER };
            canvas.draw_round_rect(
                row,
                10,
                Some(fill),
                Some((border, if selected { 2 } else { 1 })),
            );
            self.hit_regions.push((row, UiAction::SelectGame(idx)));

            canvas.draw_text(
                Rect::new(42, y + 10, 420, 24),
                &game.name,
                15,
                true,
                TEXT,
                TextAlign::Left,
            );
            canvas.draw_text(
                Rect::new(42, y + 36, width - 260, 20),
                &format!("Folder: {}", game.folder_path),
                12,
                false,
                MUTED,
                TextAlign::Left,
            );

            let tag = format!(
                "{} | {} | {}",
                game.arch, game.dll_name, game.installed_date
            );
            canvas.draw_text(
                Rect::new(width - 290, y + 22, 248, 24),
                &tag,
                12,
                true,
                PRIMARY,
                TextAlign::Right,
            );

            y += 78;
            if y > 490 {
                break;
            }
        }

        let btn_y = y + 12;
        self.draw_button(
            canvas,
            Rect::new(24, btn_y, 220, 40),
            "Install to Game Folder",
            PRIMARY,
            PRIMARY_DARK,
            TEXT,
            UiAction::InstallGame,
        );
        self.draw_button(
            canvas,
            Rect::new(258, btn_y, 200, 40),
            "Uninstall Selected",
            CARD_ALT,
            DANGER,
            TEXT,
            UiAction::UninstallGame,
        );
    }

    fn paint_diag_screen(&self, canvas: &mut Canvas<'_>, width: i32) {
        canvas.draw_text(
            Rect::new(24, 72, width - 48, 28),
            "Diagnostics & Telemetry Policy (FR-DIAG)",
            18,
            true,
            TEXT,
            TextAlign::Left,
        );

        let info_card = Rect::new(24, 110, width - 48, 134);
        canvas.draw_round_rect(info_card, 10, Some(CARD), Some((BORDER, 1)));
        let x64_ok = find_proxy_dll(PeArch::X64, DEFAULT_PROXY_DLL_NAME).is_some();
        let x86_ok = find_proxy_dll(PeArch::X86, DEFAULT_PROXY_DLL_NAME).is_some();
        let lines = [
            format!(
                "App Version: {}   |   dinput8.dll: {}   |   Poll Rate: {} Hz",
                env!("CARGO_PKG_VERSION"),
                if self.input.is_dinput8_available() {
                    "Found"
                } else {
                    "MISSING"
                },
                self.input.poll_rate().hz()
            ),
            format!(
                "Proxy DLLs: x64={}   |   x86={}   |   Profiles Dir: {}",
                if x64_ok { "Ready" } else { "Not found" },
                if x86_ok { "Ready" } else { "Not found" },
                self.profiles_dir.display()
            ),
            format!("Log File: {}", default_log_path().display()),
            "Privacy: Zero telemetry. PadBridge never collects or sends data anywhere (FR-DIAG-3)."
                .to_string(),
        ];
        let mut ly = 122;
        for (i, line) in lines.iter().enumerate() {
            canvas.draw_text(
                Rect::new(40, ly, width - 80, 22),
                line,
                13,
                i == 3,
                if i == 3 { SUCCESS } else { TEXT },
                TextAlign::Left,
            );
            ly += 27;
        }

        // Shared Memory & Proxy Heartbeat per slot
        let shm_card = Rect::new(24, 258, width - 48, 170);
        canvas.draw_round_rect(shm_card, 10, Some(CARD), Some((BORDER, 1)));
        canvas.draw_text(
            Rect::new(40, 268, width - 80, 22),
            "Shared Memory Slots (Local\\PadBridgeSharedMemory_v1)",
            14,
            true,
            TEXT,
            TextAlign::Left,
        );

        let now = tick_count_ms();
        let shm_opt = SharedXInputMemory::open_existing(SHARED_MEMORY_NAME).ok();
        let mapper_active = shm_opt
            .as_ref()
            .is_some_and(|s| s.layout().is_mapper_active(now));
        let mut sy = 298;
        for slot_idx in 0..SHARED_SLOT_COUNT {
            let (conn, pkt, rumble, proxy_hb) = if let Some(shm) = &shm_opt {
                let snap = shm.layout().read_slot_state(slot_idx, now);
                let r = shm.layout().read_rumble(slot_idx);
                let hb = shm.layout().proxy_heartbeat_ms(slot_idx);
                (snap.connected, snap.state.dw_packet_number, r, hb)
            } else {
                (false, 0, Default::default(), 0)
            };
            let proxy_live = proxy_hb != 0 && now.saturating_sub(proxy_hb) <= HEARTBEAT_STALE_MS;
            let row_text = format!(
                "Slot {}: Mapper={}  |  Device={}  |  Packet={}  |  Proxy DLL={}  |  Rumble=({},{})",
                slot_idx + 1,
                if mapper_active { "Active" } else { "Idle" },
                if conn { "Connected" } else { "Empty" },
                pkt,
                if proxy_live {
                    "Heartbeat OK"
                } else {
                    "Not attached"
                },
                rumble.left,
                rumble.right
            );
            canvas.draw_text(
                Rect::new(40, sy, width - 80, 22),
                &row_text,
                12,
                false,
                if proxy_live { SUCCESS } else { MUTED },
                TextAlign::Left,
            );
            sy += 28;
        }

        // DirectInput summary
        let di_card = Rect::new(24, 442, width - 48, 160);
        canvas.draw_round_rect(di_card, 10, Some(CARD), Some((BORDER, 1)));
        let devs = self.input.devices();
        canvas.draw_text(
            Rect::new(40, 452, width - 80, 22),
            &format!("Detected DirectInput Devices ({})", devs.len()),
            14,
            true,
            TEXT,
            TextAlign::Left,
        );
        let mut dy = 482;
        if devs.is_empty() {
            canvas.draw_text(
                Rect::new(40, dy, width - 80, 22),
                "None attached.",
                12,
                false,
                MUTED,
                TextAlign::Left,
            );
        } else {
            for (idx, d) in devs.iter().take(4).enumerate() {
                canvas.draw_text(
                    Rect::new(40, dy, width - 80, 22),
                    &format!(
                        "[{}] {} | VID:{:04X} PID:{:04X} | {} | {}",
                        idx + 1,
                        d.name,
                        d.vid,
                        d.pid,
                        d.status.label(),
                        d.guid
                    ),
                    12,
                    false,
                    MUTED,
                    TextAlign::Left,
                );
                dy += 26;
            }
        }
    }
}

impl WindowHandler for PrototypeApp {
    fn paint(&mut self, canvas: &mut Canvas<'_>) {
        self.hit_regions.clear();
        let w = canvas.width();
        let h = canvas.height();

        canvas.fill_rect(Rect::new(0, 0, w, h), BG);
        self.paint_top_bar(canvas, w);

        match self.tab {
            ScreenTab::Devices => self.paint_devices_screen(canvas, w),
            ScreenTab::Mapping => self.paint_mapping_screen(canvas, w, h),
            ScreenTab::Test => self.paint_test_screen(canvas, w),
            ScreenTab::Games => self.paint_games_screen(canvas, w),
            ScreenTab::Diag => self.paint_diag_screen(canvas, w),
        }

        self.paint_status_bar(canvas, w, h);
    }

    fn on_event(&mut self, event: AppEvent, window: &WindowHandle) {
        match event {
            AppEvent::Created => {
                self.refresh_devices_with_status(window, false);
            }
            AppEvent::MouseDown { x, y } => {
                let clicked = self
                    .hit_regions
                    .iter()
                    .rev()
                    .find(|(rect, _)| rect.contains(x, y))
                    .map(|(_, action)| action.clone());
                if let Some(action) = clicked {
                    self.handle_action(action, window);
                }
            }
            AppEvent::MouseMove { .. } => {}
            AppEvent::Timer => {
                let mut needs_redraw = false;
                self.tick = self.tick.wrapping_add(1);

                if self.tick.is_multiple_of(60) {
                    self.refresh_devices_with_status(window, true);
                }

                if let Some(svc) = &self.mapper {
                    if !svc.is_running() {
                        let _ = self.mapper.take();
                        self.mapper_telemetry = MapperTelemetry::default();
                        self.status_message = "Mapper stopped externally.".to_string();
                        window.set_tray_tooltip("PadBridge — Stopped");
                        needs_redraw = true;
                    } else if self.tick.is_multiple_of(10) {
                        let tel = svc.telemetry();
                        if !tel.last_event.is_empty()
                            && tel.last_event != self.mapper_telemetry.last_event
                        {
                            self.status_message = tel.last_event.clone();
                            needs_redraw = true;
                        } else if tel.active_slots != self.mapper_telemetry.active_slots {
                            needs_redraw = true;
                        }
                        self.mapper_telemetry = tel;
                    }
                }

                if self.tab == ScreenTab::Test || self.capturing.is_some() {
                    self.latest_raw = self.input.poll_device(self.selected_device, Some(window));

                    if let Some(session) = self.capturing.clone() {
                        if let Some(src) =
                            detect_physical_input(&session.baseline, &self.latest_raw)
                        {
                            if self.try_assign_captured_source(session.target, src) {
                                needs_redraw = true;
                            }
                        } else if session.ticks_remaining <= 1 {
                            self.capturing = None;
                            self.status_message =
                                format!("Capture timed out for '{}'.", session.target.label());
                            needs_redraw = true;
                        } else if let Some(active) = &mut self.capturing {
                            active.ticks_remaining -= 1;
                        }
                    }

                    let mapped = map_input(&self.latest_raw, &self.profile);
                    if mapped != self.last_mapped {
                        self.last_mapped = mapped;
                        if self.tab == ScreenTab::Test {
                            needs_redraw = true;
                        }
                    }
                }

                if needs_redraw {
                    window.invalidate();
                }
            }
            AppEvent::TrayLeftClick => {
                window.show();
            }
            AppEvent::TrayRightClick => {}
            AppEvent::TrayMenuCommand(cmd) => match cmd {
                TRAY_CMD_TOGGLE_MAP => {
                    self.toggle_mapping(window);
                    window.invalidate();
                }
                TRAY_CMD_OPEN => {
                    window.show();
                }
                TRAY_CMD_EXIT => {
                    if let Some(svc) = self.mapper.take() {
                        svc.stop();
                    }
                    window.quit();
                }
                _ => {}
            },
            AppEvent::CloseRequested => {
                if let Some(svc) = self.mapper.take() {
                    svc.stop();
                }
                window.quit();
            }
        }
    }

    fn tray_menu_items(&self) -> Vec<TrayMenuItem> {
        vec![
            TrayMenuItem::Action {
                id: TRAY_CMD_TOGGLE_MAP,
                label: if self.is_mapper_running() {
                    "Stop Mapping".to_string()
                } else {
                    "Start Mapping".to_string()
                },
            },
            TrayMenuItem::Action {
                id: TRAY_CMD_OPEN,
                label: "Open Window".to_string(),
            },
            TrayMenuItem::Separator,
            TrayMenuItem::Action {
                id: TRAY_CMD_EXIT,
                label: "Exit".to_string(),
            },
        ]
    }
}

pub fn run_gui() -> Result<(), String> {
    let config = WindowConfig {
        title: "PadBridge".to_string(),
        width: 960,
        height: 660,
        tray_tooltip: "PadBridge — Stopped".to_string(),
        timer_ms: 33,
    };
    run_window(config, PrototypeApp::new())
}
