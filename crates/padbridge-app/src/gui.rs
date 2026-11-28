use std::collections::HashSet;
use std::path::PathBuf;

use padbridge_core::capture::{CaptureExpectation, detect_physical_input_for, is_near_neutral};
use padbridge_core::config::{
    find_matching_profile, parse_profile_file, profile_filename_for_device, save_profile_file,
};
use padbridge_core::game::GameEntry;
use padbridge_core::games_store::load_games_list;
use padbridge_core::mapping::{MappingProfile, PhysicalSource, map_input};
use padbridge_core::pe::PeArch;
use padbridge_core::state::{
    DeviceInfo, DeviceStatus, RawInputState, XboxButton, XboxGamepadState,
};
use padbridge_ffi::{
    AppEvent, Canvas, Color, Rect, SharedXInputMemory, TextAlign, TrayMenuItem, WindowConfig,
    WindowHandle, WindowHandler, current_process_id, is_dinput8_available, pick_game_exe_dialog,
    run_window, scan_new_process_exe_paths, tick_count_ms,
};
use padbridge_input::{DirectInputManager, PollRate};
use padbridge_xinput::shm::{HEARTBEAT_STALE_MS, SHARED_MEMORY_NAME, SHARED_SLOT_COUNT};

use crate::installer::{
    DEFAULT_PROXY_DLL_NAME, DiscoveredGame, default_games_list_path, discover_installed_games,
    find_proxy_dll, install_to_game_target, is_auto_attachable_game_exe,
    sync_profile_to_installed_games, uninstall_from_game_folder,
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
const SUCCESS_BG: Color = Color::new(20, 56, 36);
const WARNING: Color = Color::new(245, 158, 11);
const WARNING_BG: Color = Color::new(72, 50, 14);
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
    const ALL: [MappingTarget; 22] = [
        MappingTarget::Button(XboxButton::A),
        MappingTarget::Button(XboxButton::B),
        MappingTarget::Button(XboxButton::X),
        MappingTarget::Button(XboxButton::Y),
        MappingTarget::Button(XboxButton::LeftShoulder),
        MappingTarget::Button(XboxButton::RightShoulder),
        MappingTarget::LeftTrigger,
        MappingTarget::RightTrigger,
        MappingTarget::Button(XboxButton::Back),
        MappingTarget::Button(XboxButton::Start),
        MappingTarget::Button(XboxButton::LeftThumb),
        MappingTarget::Button(XboxButton::RightThumb),
        MappingTarget::Button(XboxButton::Guide),
        MappingTarget::DpadPov,
        MappingTarget::Button(XboxButton::DpadUp),
        MappingTarget::Button(XboxButton::DpadDown),
        MappingTarget::Button(XboxButton::DpadLeft),
        MappingTarget::Button(XboxButton::DpadRight),
        MappingTarget::LeftX,
        MappingTarget::LeftY,
        MappingTarget::RightX,
        MappingTarget::RightY,
    ];

    const WIZARD_SEQUENCE: [MappingTarget; 19] = [
        MappingTarget::Button(XboxButton::A),
        MappingTarget::Button(XboxButton::B),
        MappingTarget::Button(XboxButton::X),
        MappingTarget::Button(XboxButton::Y),
        MappingTarget::Button(XboxButton::LeftShoulder),
        MappingTarget::Button(XboxButton::RightShoulder),
        MappingTarget::LeftTrigger,
        MappingTarget::RightTrigger,
        MappingTarget::Button(XboxButton::Back),
        MappingTarget::Button(XboxButton::Start),
        MappingTarget::Button(XboxButton::LeftThumb),
        MappingTarget::Button(XboxButton::RightThumb),
        MappingTarget::Button(XboxButton::DpadUp),
        MappingTarget::Button(XboxButton::DpadDown),
        MappingTarget::Button(XboxButton::DpadLeft),
        MappingTarget::Button(XboxButton::DpadRight),
        MappingTarget::LeftX,
        MappingTarget::LeftY,
        MappingTarget::RightX,
    ];

    fn wizard_steps() -> &'static [MappingTarget] {
        const FULL: [MappingTarget; 20] = [
            MappingTarget::Button(XboxButton::A),
            MappingTarget::Button(XboxButton::B),
            MappingTarget::Button(XboxButton::X),
            MappingTarget::Button(XboxButton::Y),
            MappingTarget::Button(XboxButton::LeftShoulder),
            MappingTarget::Button(XboxButton::RightShoulder),
            MappingTarget::LeftTrigger,
            MappingTarget::RightTrigger,
            MappingTarget::Button(XboxButton::Back),
            MappingTarget::Button(XboxButton::Start),
            MappingTarget::Button(XboxButton::LeftThumb),
            MappingTarget::Button(XboxButton::RightThumb),
            MappingTarget::Button(XboxButton::DpadUp),
            MappingTarget::Button(XboxButton::DpadDown),
            MappingTarget::Button(XboxButton::DpadLeft),
            MappingTarget::Button(XboxButton::DpadRight),
            MappingTarget::LeftX,
            MappingTarget::LeftY,
            MappingTarget::RightX,
            MappingTarget::RightY,
        ];
        let _ = Self::WIZARD_SEQUENCE;
        &FULL
    }

    fn label(self) -> &'static str {
        match self {
            MappingTarget::Button(b) => b.label(),
            MappingTarget::LeftX => "Left Stick X (Right)",
            MappingTarget::LeftY => "Left Stick Y (Up)",
            MappingTarget::RightX => "Right Stick X (Right)",
            MappingTarget::RightY => "Right Stick Y (Up)",
            MappingTarget::LeftTrigger => "Left Trigger (LT)",
            MappingTarget::RightTrigger => "Right Trigger (RT)",
            MappingTarget::DpadPov => "D-Pad (POV Hat)",
        }
    }

    fn prompt(self) -> &'static str {
        match self {
            MappingTarget::Button(XboxButton::A) => "Press [A] (bottom button, e.g. Cross)",
            MappingTarget::Button(XboxButton::B) => "Press [B] (right button, e.g. Circle)",
            MappingTarget::Button(XboxButton::X) => "Press [X] (left button, e.g. Square)",
            MappingTarget::Button(XboxButton::Y) => "Press [Y] (top button, e.g. Triangle)",
            MappingTarget::Button(XboxButton::LeftShoulder) => "Press [LB / L1] (left bumper)",
            MappingTarget::Button(XboxButton::RightShoulder) => "Press [RB / R1] (right bumper)",
            MappingTarget::LeftTrigger => "Press/pull [LT / L2] (left trigger)",
            MappingTarget::RightTrigger => "Press/pull [RT / R2] (right trigger)",
            MappingTarget::Button(XboxButton::Back) => "Press [Back / Select / Share]",
            MappingTarget::Button(XboxButton::Start) => "Press [Start / Options]",
            MappingTarget::Button(XboxButton::LeftThumb) => {
                "Press [L3] (click Left Stick down, or Skip)"
            }
            MappingTarget::Button(XboxButton::RightThumb) => {
                "Press [R3] (click Right Stick down, or Skip)"
            }
            MappingTarget::Button(XboxButton::Guide) => "Press [Xbox Guide] button (or Skip)",
            MappingTarget::DpadPov | MappingTarget::Button(XboxButton::DpadUp) => {
                "Press [D-Pad UP] on directional pad"
            }
            MappingTarget::Button(XboxButton::DpadDown) => "Press [D-Pad DOWN]",
            MappingTarget::Button(XboxButton::DpadLeft) => "Press [D-Pad LEFT]",
            MappingTarget::Button(XboxButton::DpadRight) => "Press [D-Pad RIGHT]",
            MappingTarget::LeftX => "Push [Left Stick -> RIGHT] all the way",
            MappingTarget::LeftY => "Push [Left Stick ^ UP] all the way",
            MappingTarget::RightX => "Push [Right Stick -> RIGHT] all the way",
            MappingTarget::RightY => "Push [Right Stick ^ UP] all the way",
        }
    }

    fn expectation(self) -> CaptureExpectation {
        match self {
            MappingTarget::LeftX
            | MappingTarget::RightX
            | MappingTarget::LeftTrigger
            | MappingTarget::RightTrigger => CaptureExpectation::PositiveAxis,
            MappingTarget::LeftY | MappingTarget::RightY => CaptureExpectation::StickUpY,
            _ => CaptureExpectation::Any,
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
struct WizardSession {
    step_index: usize,
    baseline: RawInputState,
    waiting_for_release: bool,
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
    StartGuidedWizard,
    SkipWizardStep,
    StopGuidedWizard,
    StartCapture(MappingTarget),
    AdjustStick(StickParam, i32),
    SaveProfile,
    ReloadProfile,
    ResetProfile,
    ToggleAutoAttach,
    RescanGames,
    EnableAllDiscovered,
    ToggleDiscoveredGame(usize),
    SelectGame(usize),
    PickGameExe,
    UninstallGame,
}

struct PrototypeApp {
    tab: ScreenTab,
    fallback_input: Option<DirectInputManager>,
    poll_rate: PollRate,
    dinput8_ok: bool,
    selected_device: usize,
    mapper: Option<MapperService>,
    mapper_telemetry: MapperTelemetry,
    profiles_dir: PathBuf,
    games_list_path: PathBuf,
    active_profile_path: Option<PathBuf>,
    profile: MappingProfile,
    capturing: Option<CaptureSession>,
    wizard: Option<WizardSession>,
    latest_raw: RawInputState,
    last_mapped: XboxGamepadState,
    tick: u64,
    auto_attach_games: bool,
    seen_pids: HashSet<u32>,
    active_game_banner: String,
    discovered_games: Vec<DiscoveredGame>,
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
        let dinput8_ok = is_dinput8_available();
        let status_message = if dinput8_ok {
            "DirectInput8 initialized — starting mapper & scanning games...".to_string()
        } else {
            "DirectInput8 (dinput8.dll) unavailable on this system.".to_string()
        };
        let games_list_path = default_games_list_path();
        let games = load_games_list(&games_list_path).unwrap_or_default();
        let discovered_games = discover_installed_games();
        Self {
            tab: ScreenTab::Devices,
            fallback_input: None,
            poll_rate: PollRate::default(),
            dinput8_ok,
            selected_device: 0,
            mapper: None,
            mapper_telemetry: MapperTelemetry::default(),
            profiles_dir: default_profiles_dir(),
            games_list_path,
            active_profile_path: None,
            profile: MappingProfile::default_generic(),
            capturing: None,
            wizard: None,
            latest_raw: RawInputState::default(),
            last_mapped: XboxGamepadState::default(),
            tick: 0,
            auto_attach_games: true,
            seen_pids: HashSet::new(),
            active_game_banner: "Waiting for any game to launch (Auto-Attach ON)...".to_string(),
            discovered_games,
            games,
            selected_game: 0,
            status_message,
            hit_regions: Vec::new(),
        }
    }

    fn devices_list(&self) -> Vec<DeviceInfo> {
        if let Some(svc) = &self.mapper
            && svc.is_running()
        {
            return svc.devices();
        }
        self.fallback_input
            .as_ref()
            .map_or_else(Vec::new, DirectInputManager::devices)
    }

    fn selected_device_info(&self) -> Option<DeviceInfo> {
        self.devices_list().into_iter().nth(self.selected_device)
    }

    fn poll_selected_raw(&mut self, window: &WindowHandle) -> RawInputState {
        if let Some(svc) = &self.mapper
            && svc.is_running()
        {
            return svc.raw_state(self.selected_device);
        }
        let mgr = self.fallback_input.get_or_insert_with(|| {
            let mut m = DirectInputManager::new();
            let _ = m.refresh_devices(Some(window));
            m
        });
        mgr.poll_device(self.selected_device, Some(window))
    }

    fn calibrate_selected_center(&mut self, window: &WindowHandle) -> bool {
        if let Some(svc) = &self.mapper
            && svc.is_running()
        {
            if let Some(cal) = svc.calibrate_center(self.selected_device) {
                self.profile.calibration = cal;
                svc.update_profile(self.profile.clone());
                return true;
            }
            return false;
        }
        let mgr = self.fallback_input.get_or_insert_with(|| {
            let mut m = DirectInputManager::new();
            let _ = m.refresh_devices(Some(window));
            m
        });
        if mgr.calibrate_center(self.selected_device) {
            if let Some(cal) = mgr.calibration(self.selected_device) {
                self.profile.calibration = cal;
            }
            return true;
        }
        false
    }

    fn active_highlight_target(&self) -> Option<MappingTarget> {
        if let Some(wiz) = &self.wizard {
            return MappingTarget::wizard_steps().get(wiz.step_index).copied();
        }
        self.capturing.as_ref().map(|c| c.target)
    }

    fn is_target_highlighted(&self, target: MappingTarget) -> bool {
        let Some(active) = self.active_highlight_target() else {
            return false;
        };
        if active == target {
            return true;
        }
        matches!(
            (active, target),
            (
                MappingTarget::DpadPov,
                MappingTarget::Button(XboxButton::DpadUp)
            ) | (
                MappingTarget::Button(XboxButton::DpadUp),
                MappingTarget::DpadPov
            )
        )
    }

    fn persist_and_sync_profile(&mut self) -> Result<PathBuf, String> {
        if let Some(dev) = self.selected_device_info() {
            self.profile.device_name = dev.name.clone();
            self.profile.device_vid = dev.vid;
            self.profile.device_pid = dev.pid;
            self.profile.device_guid = dev.guid.clone();
            if let Some(mgr) = &self.fallback_input
                && let Some(cal) = mgr.calibration(self.selected_device)
            {
                self.profile.calibration = cal;
            }
            let path = self
                .active_profile_path
                .clone()
                .unwrap_or_else(|| self.profiles_dir.join(profile_filename_for_device(&dev)));
            save_profile_file(&path, &self.profile).map_err(|e| e.to_string())?;
            self.active_profile_path = Some(path.clone());
            if let Some(svc) = &self.mapper {
                svc.update_profile(self.profile.clone());
            }
            let _ = sync_profile_to_installed_games(&self.profile, &self.games_list_path);
            Ok(path)
        } else {
            let path = self.profiles_dir.join("default.padbridge");
            save_profile_file(&path, &self.profile).map_err(|e| e.to_string())?;
            self.active_profile_path = Some(path.clone());
            if let Some(svc) = &self.mapper {
                svc.update_profile(self.profile.clone());
            }
            let _ = sync_profile_to_installed_games(&self.profile, &self.games_list_path);
            Ok(path)
        }
    }

    fn load_profile_for_selected_device(&mut self) -> Option<String> {
        let dev = self.selected_device_info()?;
        if let Some((path, loaded)) = find_matching_profile(&self.profiles_dir, &dev) {
            let rate = match loaded.poll_hz {
                125 => PollRate::Hz125,
                500 => PollRate::Hz500,
                1000 => PollRate::Hz1000,
                _ => PollRate::Hz250,
            };
            self.poll_rate = rate;
            if let Some(mgr) = &mut self.fallback_input {
                mgr.set_poll_rate(rate);
                mgr.set_calibration(self.selected_device, loaded.calibration);
            }
            self.profile = loaded;
            self.active_profile_path = Some(path.clone());
            if let Some(svc) = &self.mapper {
                svc.update_poll_rate(rate);
                svc.update_profile(self.profile.clone());
            }
            Some(format!("Loaded profile '{}'", path.display()))
        } else {
            self.profile = MappingProfile::for_device(&dev);
            let target_path = self.profiles_dir.join(profile_filename_for_device(&dev));
            self.active_profile_path = Some(target_path);
            if let Some(svc) = &self.mapper {
                svc.update_profile(self.profile.clone());
            }
            None
        }
    }

    fn current_mapped_state(&self) -> XboxGamepadState {
        map_input(&self.latest_raw, &self.profile)
    }

    fn refresh_devices_with_status(&mut self, window: &WindowHandle, silent_if_unchanged: bool) {
        if let Some(svc) = &self.mapper
            && svc.is_running()
        {
            if !silent_if_unchanged {
                svc.request_refresh();
            }
            let devices = svc.devices();
            if self.selected_device >= devices.len() && !devices.is_empty() {
                self.selected_device = 0;
            }
            let connected = devices
                .iter()
                .filter(|d| d.status == DeviceStatus::Connected)
                .count();
            if self.active_profile_path.is_none() && !devices.is_empty() {
                let _ = self.load_profile_for_selected_device();
                window.invalidate();
            }
            if !silent_if_unchanged {
                self.status_message = format!("DirectInput: {connected} controller(s) connected.");
                window.invalidate();
            }
            return;
        }

        let mgr = self
            .fallback_input
            .get_or_insert_with(DirectInputManager::new);
        match mgr.refresh_devices(Some(window)) {
            Ok(summary) => {
                let devices = mgr.devices();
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

    fn ensure_mapper_started(&mut self, window: &WindowHandle) {
        if self.is_mapper_running() {
            return;
        }
        // Release any UI-thread DirectInput handles so `MapperService` is the sole DirectInput owner.
        self.fallback_input = None;
        let rate = self.poll_rate;
        match MapperService::start(self.profiles_dir.clone(), rate, None) {
            Ok(svc) => {
                self.mapper_telemetry = svc.telemetry();
                let connected = svc
                    .devices()
                    .iter()
                    .filter(|d| d.status == DeviceStatus::Connected)
                    .count();
                self.mapper = Some(svc);
                let note = self.load_profile_for_selected_device();
                self.status_message = match note {
                    Some(n) => format!(
                        "Mapper running ({} Hz, {connected} connected). {n}.",
                        rate.hz()
                    ),
                    None => format!(
                        "Mapper running at {} Hz ({connected} controller(s) ready).",
                        rate.hz()
                    ),
                };
                window.set_tray_tooltip(&format!("PadBridge — Running ({} Hz)", rate.hz()));
            }
            Err(err) => {
                self.status_message = format!("Failed to start mapper: {err}");
            }
        }
    }

    fn toggle_mapping(&mut self, window: &WindowHandle) {
        if let Some(svc) = self.mapper.take() {
            svc.stop();
            self.mapper_telemetry = MapperTelemetry::default();
            self.refresh_devices_with_status(window, false);
            self.status_message = "Mapper stopped and shared memory cleared.".to_string();
            window.set_tray_tooltip("PadBridge — Stopped");
        } else {
            self.ensure_mapper_started(window);
        }
    }

    fn is_folder_installed(&self, folder: &std::path::Path) -> Option<usize> {
        let target = folder.to_string_lossy();
        self.games
            .iter()
            .position(|g| g.folder_path.eq_ignore_ascii_case(&target))
    }

    fn poll_auto_attach_running_games(&mut self) -> bool {
        if !self.auto_attach_games {
            return false;
        }
        let own_pid = current_process_id();
        let newly_spawned = scan_new_process_exe_paths(&mut self.seen_pids);
        let mut changed = false;

        for (pid, exe_path) in newly_spawned {
            if !is_auto_attachable_game_exe(&exe_path, own_pid, pid) {
                continue;
            }
            let Some(folder) = exe_path.parent() else {
                continue;
            };

            if self.is_folder_installed(folder).is_some() {
                let _ = sync_profile_to_installed_games(&self.profile, &self.games_list_path);
                let game_title = folder
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Game");
                self.active_game_banner =
                    format!("Active game detected: {game_title} (Proxy ready & synced)");
                changed = true;
                continue;
            }

            match install_to_game_target(&exe_path, &self.profile, &self.games_list_path) {
                Ok(entry) => {
                    log_info(&format!(
                        "Auto-attached {} ({}) into '{}'",
                        entry.dll_name, entry.arch, entry.folder_path
                    ));
                    self.games = load_games_list(&self.games_list_path)
                        .unwrap_or_else(|_| vec![entry.clone()]);
                    self.active_game_banner = format!(
                        "Auto-attached '{}' on launch (XInput proxy active)!",
                        entry.name
                    );
                    self.status_message = format!(
                        "Auto-attached XInput proxy ({}) to '{}'.",
                        entry.arch, entry.name
                    );
                    changed = true;
                }
                Err(err) => {
                    log_error(&format!(
                        "Auto-attach failed for '{}': {err}",
                        exe_path.display()
                    ));
                }
            }
        }
        changed
    }

    fn describe_target_source(&self, target: MappingTarget) -> String {
        match target {
            MappingTarget::Button(btn) => {
                let direct = self
                    .profile
                    .buttons
                    .get(&btn)
                    .copied()
                    .unwrap_or(PhysicalSource::None);
                if direct == PhysicalSource::None
                    && matches!(
                        btn,
                        XboxButton::DpadUp
                            | XboxButton::DpadDown
                            | XboxButton::DpadLeft
                            | XboxButton::DpadRight
                    )
                    && let Some(pov) = self.profile.dpad_pov
                {
                    return format!("POV Hat {} (8-way)", pov + 1);
                }
                direct.describe()
            }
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
        let _ = self.persist_and_sync_profile();
        self.status_message = format!("Cleared mapping for {} (saved).", target.label());
    }

    fn try_assign_captured_source(
        &mut self,
        target: MappingTarget,
        source: PhysicalSource,
    ) -> bool {
        // Special handling: pressing a POV hat on DpadUp or DpadPov binds 8-way POV D-Pad!
        if let PhysicalSource::Pov { index } = source {
            if matches!(
                target,
                MappingTarget::DpadPov
                    | MappingTarget::Button(XboxButton::DpadUp)
                    | MappingTarget::Button(XboxButton::DpadDown)
                    | MappingTarget::Button(XboxButton::DpadLeft)
                    | MappingTarget::Button(XboxButton::DpadRight)
            ) {
                self.profile.dpad_pov = Some(index);
                for b in [
                    XboxButton::DpadUp,
                    XboxButton::DpadDown,
                    XboxButton::DpadLeft,
                    XboxButton::DpadRight,
                ] {
                    self.profile.buttons.insert(b, PhysicalSource::None);
                }
                self.capturing = None;
                let _ = self.persist_and_sync_profile();
                self.status_message = format!(
                    "Mapped POV Hat {} -> 8-way D-Pad (saved & live).",
                    index + 1
                );
                return true;
            }
            return false;
        }

        let effective_target = if target == MappingTarget::DpadPov {
            MappingTarget::Button(XboxButton::DpadUp)
        } else {
            target
        };

        let compatible = matches!(
            (effective_target, source),
            (
                MappingTarget::Button(_),
                PhysicalSource::Button(_) | PhysicalSource::Axis { .. }
            ) | (
                MappingTarget::LeftX
                    | MappingTarget::LeftY
                    | MappingTarget::RightX
                    | MappingTarget::RightY
                    | MappingTarget::LeftTrigger
                    | MappingTarget::RightTrigger,
                PhysicalSource::Axis { .. } | PhysicalSource::Button(_),
            )
        );
        if !compatible {
            return false;
        }

        // Keep 1-to-1 physical source mapping (PRD 8.2).
        self.profile.clear_source(source);
        if matches!(
            effective_target,
            MappingTarget::Button(
                XboxButton::DpadUp
                    | XboxButton::DpadDown
                    | XboxButton::DpadLeft
                    | XboxButton::DpadRight
            )
        ) {
            self.profile.dpad_pov = None;
        }

        match effective_target {
            MappingTarget::Button(btn) => {
                self.profile.buttons.insert(btn, source);
            }
            MappingTarget::LeftX => self.profile.left_x = source,
            MappingTarget::LeftY => self.profile.left_y = source,
            MappingTarget::RightX => self.profile.right_x = source,
            MappingTarget::RightY => self.profile.right_y = source,
            MappingTarget::LeftTrigger => self.profile.left_trigger = source,
            MappingTarget::RightTrigger => self.profile.right_trigger = source,
            MappingTarget::DpadPov => {}
        }

        self.capturing = None;
        let _ = self.persist_and_sync_profile();
        self.status_message = format!(
            "Mapped {} -> {} (auto-saved & live).",
            source.describe(),
            effective_target.label()
        );
        true
    }

    fn start_guided_wizard(&mut self, window: &WindowHandle) {
        if self.devices_list().is_empty() {
            self.status_message =
                "Plug in a controller first before starting Guided Calibration.".to_string();
            return;
        }
        let _ = self.calibrate_selected_center(window);
        self.latest_raw = self.poll_selected_raw(window);
        self.capturing = None;
        self.tab = ScreenTab::Test;
        self.wizard = Some(WizardSession {
            step_index: 0,
            baseline: self.latest_raw.clone(),
            waiting_for_release: false,
        });
        let first = MappingTarget::wizard_steps()[0];
        self.status_message = format!("Guided Calibration started — {}", first.prompt());
    }

    fn advance_wizard(&mut self, bound_pov_hat: bool) {
        let steps = MappingTarget::wizard_steps();
        let Some(mut wiz) = self.wizard.take() else {
            return;
        };

        let current_target = steps[wiz.step_index];
        if bound_pov_hat && current_target == MappingTarget::Button(XboxButton::DpadUp) {
            // Skip DpadDown/Left/Right since 8-way POV hat covers all 4 directions!
            while wiz.step_index + 1 < steps.len()
                && matches!(
                    steps[wiz.step_index + 1],
                    MappingTarget::Button(
                        XboxButton::DpadDown | XboxButton::DpadLeft | XboxButton::DpadRight
                    )
                )
            {
                wiz.step_index += 1;
            }
        }

        if wiz.step_index + 1 >= steps.len() {
            let _ = self.persist_and_sync_profile();
            self.status_message =
                "Guided Calibration complete! Profile saved & synced to games.".to_string();
        } else {
            wiz.step_index += 1;
            wiz.waiting_for_release = true;
            let next_target = steps[wiz.step_index];
            self.status_message = format!(
                "Step {}/{}: Release control, then {}",
                wiz.step_index + 1,
                steps.len(),
                next_target.prompt()
            );
            self.wizard = Some(wiz);
        }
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
        let _ = self.persist_and_sync_profile();
        self.status_message = "Updated stick tuning (auto-saved & live).".to_string();
    }

    fn handle_action(&mut self, action: UiAction, window: &WindowHandle) {
        match action {
            UiAction::SwitchTab(tab) => {
                self.tab = tab;
                self.capturing = None;
                if tab != ScreenTab::Test {
                    self.wizard = None;
                }
                if tab == ScreenTab::Test {
                    self.latest_raw = self.poll_selected_raw(window);
                }
                window.invalidate();
            }
            UiAction::HideToTray => {
                self.status_message = "Window hidden to tray (Mapper stays active).".to_string();
                window.hide();
            }
            UiAction::SelectDevice(idx) => {
                let devs = self.devices_list();
                if idx < devs.len() {
                    self.selected_device = idx;
                    let name = devs[idx].name.clone();
                    let note = self.load_profile_for_selected_device();
                    self.status_message = match note {
                        Some(n) => format!("Selected '{name}'. {n}."),
                        None => format!("Selected '{name}' (smart default profile ready)."),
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
                let next = self.poll_rate.next();
                self.poll_rate = next;
                if let Some(mgr) = &mut self.fallback_input {
                    mgr.set_poll_rate(next);
                }
                self.profile.poll_hz = next.hz();
                if let Some(svc) = &self.mapper {
                    svc.update_poll_rate(next);
                    window.set_tray_tooltip(&format!("PadBridge — Running ({} Hz)", next.hz()));
                }
                let _ = self.persist_and_sync_profile();
                self.status_message = format!("Polling rate set to {} Hz.", next.hz());
                window.invalidate();
            }
            UiAction::CalibrateCenter => {
                if self.calibrate_selected_center(window) {
                    self.latest_raw = self.poll_selected_raw(window);
                    let _ = self.persist_and_sync_profile();
                    self.status_message =
                        "Zeroed resting stick center & saved calibration.".to_string();
                } else {
                    self.status_message = "No controller selected to calibrate.".to_string();
                }
                window.invalidate();
            }
            UiAction::StartGuidedWizard => {
                self.start_guided_wizard(window);
                window.invalidate();
            }
            UiAction::SkipWizardStep => {
                if let Some(mut wiz) = self.wizard.clone() {
                    let steps = MappingTarget::wizard_steps();
                    if wiz.step_index + 1 >= steps.len() {
                        self.wizard = None;
                        let _ = self.persist_and_sync_profile();
                        self.status_message = "Guided Calibration finished & saved!".to_string();
                    } else {
                        wiz.step_index += 1;
                        wiz.waiting_for_release = false;
                        self.latest_raw = self.poll_selected_raw(window);
                        wiz.baseline = self.latest_raw.clone();
                        let next_t = steps[wiz.step_index];
                        self.status_message = format!(
                            "Skipped — Step {}/{}: {}",
                            wiz.step_index + 1,
                            steps.len(),
                            next_t.prompt()
                        );
                        self.wizard = Some(wiz);
                    }
                }
                window.invalidate();
            }
            UiAction::StopGuidedWizard => {
                self.wizard = None;
                self.capturing = None;
                let _ = self.persist_and_sync_profile();
                self.status_message = "Calibration closed (changes saved).".to_string();
                window.invalidate();
            }
            UiAction::StartCapture(target) => {
                self.wizard = None;
                if let Some(session) = &self.capturing
                    && session.target == target
                {
                    self.clear_mapping_target(target);
                } else {
                    self.latest_raw = self.poll_selected_raw(window);
                    self.capturing = Some(CaptureSession {
                        target,
                        baseline: self.latest_raw.clone(),
                        ticks_remaining: 300,
                    });
                    self.status_message =
                        format!("{} (click control again to clear)", target.prompt());
                }
                window.invalidate();
            }
            UiAction::AdjustStick(param, delta) => {
                self.adjust_stick_param(param, delta);
                window.invalidate();
            }
            UiAction::SaveProfile => {
                match self.persist_and_sync_profile() {
                    Ok(path) => {
                        self.status_message =
                            format!("Saved profile '{}' & synced to games.", path.display());
                    }
                    Err(err) => {
                        self.status_message = format!("Save failed: {err}");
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
                            self.poll_rate = rate;
                            if let Some(mgr) = &mut self.fallback_input {
                                mgr.set_poll_rate(rate);
                                mgr.set_calibration(self.selected_device, loaded.calibration);
                            }
                            self.profile = loaded;
                            if let Some(svc) = &self.mapper {
                                svc.update_poll_rate(rate);
                                svc.update_profile(self.profile.clone());
                            }
                            self.capturing = None;
                            self.wizard = None;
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
                self.profile = match self.selected_device_info() {
                    Some(dev) => MappingProfile::for_device(&dev),
                    None => MappingProfile::default_generic(),
                };
                self.capturing = None;
                self.wizard = None;
                let _ = self.persist_and_sync_profile();
                self.status_message =
                    "Profile reset to smart controller defaults & saved.".to_string();
                window.invalidate();
            }
            UiAction::ToggleAutoAttach => {
                self.auto_attach_games = !self.auto_attach_games;
                self.seen_pids.clear();
                self.active_game_banner = if self.auto_attach_games {
                    "Auto-Attach ON: Launch any game and PadBridge attaches automatically."
                        .to_string()
                } else {
                    "Auto-Attach OFF: Enable games from the detected list below.".to_string()
                };
                self.status_message = self.active_game_banner.clone();
                window.invalidate();
            }
            UiAction::RescanGames => {
                self.discovered_games = discover_installed_games();
                self.games = load_games_list(&self.games_list_path).unwrap_or_default();
                self.status_message = format!(
                    "Auto-detected {} installed game(s) on this PC.",
                    self.discovered_games.len()
                );
                window.invalidate();
            }
            UiAction::EnableAllDiscovered => {
                let mut count = 0usize;
                let list = self.discovered_games.clone();
                for g in list {
                    if g.has_anticheat || self.is_folder_installed(&g.folder_path).is_some() {
                        continue;
                    }
                    if install_to_game_target(&g.exe_path, &self.profile, &self.games_list_path)
                        .is_ok()
                    {
                        count += 1;
                    }
                }
                self.games = load_games_list(&self.games_list_path).unwrap_or_default();
                self.status_message = format!(
                    "Enabled PadBridge XInput proxy for {count} detected game(s) — ready to play!"
                );
                window.invalidate();
            }
            UiAction::ToggleDiscoveredGame(idx) => {
                if let Some(disc) = self.discovered_games.get(idx).cloned() {
                    if let Some(installed_idx) = self.is_folder_installed(&disc.folder_path) {
                        if let Some(entry) = self.games.get(installed_idx).cloned() {
                            match uninstall_from_game_folder(&entry, &self.games_list_path) {
                                Ok(removed) => {
                                    self.games =
                                        load_games_list(&self.games_list_path).unwrap_or_default();
                                    self.status_message = format!(
                                        "Disabled PadBridge on '{}' (removed {removed} file(s)).",
                                        disc.name
                                    );
                                }
                                Err(err) => {
                                    self.status_message = format!("Disable failed: {err}");
                                }
                            }
                        }
                    } else {
                        if disc.has_anticheat
                            && !window.confirm_warning(
                                "PadBridge — Anti-Cheat Warning",
                                "Anti-cheat files were detected in this game folder.\n\
                                 Online anti-cheat may flag extra DLLs; PadBridge never claims ban safety.\n\n\
                                 Enable proxy DLLs anyway?",
                            )
                        {
                            self.status_message = "Cancelled enabling anti-cheat game.".to_string();
                            window.invalidate();
                            return;
                        }
                        match install_to_game_target(
                            &disc.exe_path,
                            &self.profile,
                            &self.games_list_path,
                        ) {
                            Ok(entry) => {
                                log_info(&format!(
                                    "Enabled {} ({}) in {}",
                                    entry.dll_name, entry.arch, entry.folder_path
                                ));
                                self.games = load_games_list(&self.games_list_path)
                                    .unwrap_or_else(|_| vec![entry.clone()]);
                                self.status_message = format!(
                                    "Enabled PadBridge ({}) for '{}' — just launch & play!",
                                    entry.arch, disc.name
                                );
                            }
                            Err(err) => {
                                self.status_message = format!("Enable failed: {err}");
                                window.show_info("PadBridge — Enable Failed", &err);
                            }
                        }
                    }
                }
                window.invalidate();
            }
            UiAction::SelectGame(idx) => {
                if idx < self.games.len() {
                    self.selected_game = idx;
                }
                window.invalidate();
            }
            UiAction::PickGameExe => {
                if let Some(exe_path) =
                    pick_game_exe_dialog(window, "Select Game .exe (Optional Manual Add)")
                {
                    if let Some(folder) = exe_path.parent()
                        && crate::installer::has_anticheat_markers(folder)
                        && !window.confirm_warning(
                            "PadBridge — Anti-Cheat Warning",
                            "Anti-cheat files were detected in this game folder.\n\
                             Online anti-cheat may flag extra DLLs; PadBridge never claims ban safety.\n\n\
                             Install proxy DLLs anyway?",
                        )
                    {
                        self.status_message = "Installation cancelled.".to_string();
                        window.invalidate();
                        return;
                    }
                    match install_to_game_target(&exe_path, &self.profile, &self.games_list_path) {
                        Ok(entry) => {
                            log_info(&format!(
                                "Installed {} ({}) to {}",
                                entry.dll_name, entry.arch, entry.folder_path
                            ));
                            self.games = load_games_list(&self.games_list_path)
                                .unwrap_or_else(|_| vec![entry.clone()]);
                            self.selected_game = self.games.len().saturating_sub(1);
                            self.status_message =
                                format!("Enabled PadBridge ({}) for '{}'.", entry.arch, entry.name);
                        }
                        Err(err) => {
                            log_error(&format!("Game install failed: {err}"));
                            self.status_message = format!("Install failed: {err}");
                            window.show_info("PadBridge — Install Failed", &err);
                        }
                    }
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
                                "Disabled PadBridge ({count} file(s) removed) from '{}'.",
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

        let badge = Rect::new(130, 16, 100, 24);
        if self.dinput8_ok {
            canvas.draw_round_rect(badge, 6, Some(SUCCESS_BG), Some((SUCCESS, 1)));
            canvas.draw_text(badge, "LIVE INPUT", 11, true, SUCCESS, TextAlign::Center);
        } else {
            canvas.draw_round_rect(badge, 6, Some(Color::new(66, 26, 26)), Some((DANGER, 1)));
            canvas.draw_text(badge, "NO DINPUT8", 11, true, DANGER, TextAlign::Center);
        }

        let tabs = [
            (ScreenTab::Devices, "Devices", 88),
            (ScreenTab::Test, "Calibrate & Test", 132),
            (ScreenTab::Mapping, "Advanced Map", 114),
            (ScreenTab::Games, "Games (Auto)", 110),
            (ScreenTab::Diag, "Diag", 74),
        ];

        let mut x = 242;
        for (tab, label, w) in tabs {
            let active = self.tab == tab;
            let rect = Rect::new(x, 12, w, 32);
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
            x += w + 8;
        }

        let tray_rect = Rect::new(width - 126, 12, 110, 32);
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
            Rect::new(24, 72, width - 48, 28),
            "DirectInput Controllers",
            18,
            true,
            TEXT,
            TextAlign::Left,
        );
        canvas.draw_text(
            Rect::new(24, 100, width - 48, 22),
            "Mapper starts automatically! Click 'Guided Calibrate' to map buttons/sticks step-by-step, then launch any game.",
            13,
            false,
            MUTED,
            TextAlign::Left,
        );

        let devices = self.devices_list();
        let mut y = 136;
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
                "Plug in a controller and wait 2 seconds or click Refresh Devices.",
                13,
                false,
                MUTED,
                TextAlign::Left,
            );
            y += 98;
        }
        for (idx, dev) in devices.iter().enumerate() {
            let selected = idx == self.selected_device;
            let card = Rect::new(24, y, width - 48, 84);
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
                Rect::new(42, y + 10, 460, 26),
                &format!("Slot {} — {}", idx + 1, dev.name),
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
                Rect::new(42, y + 38, width - 250, 20),
                &meta,
                13,
                false,
                MUTED,
                TextAlign::Left,
            );
            canvas.draw_text(
                Rect::new(42, y + 58, width - 250, 18),
                &format!("GUID: {}", dev.guid),
                11,
                false,
                MUTED,
                TextAlign::Left,
            );

            let connected = dev.status == DeviceStatus::Connected;
            let pill = Rect::new(width - 178, y + 26, 130, 32);
            let pill_bg = if connected {
                SUCCESS_BG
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

            y += 94;
        }

        let btn_y = y + 12;
        self.draw_button(
            canvas,
            Rect::new(24, btn_y, 205, 42),
            "Guided Calibrate Stik",
            WARNING,
            WARNING,
            BG,
            UiAction::StartGuidedWizard,
        );

        let running = self.is_mapper_running();
        let map_label = if running {
            "Stop Mapping"
        } else {
            "Start Mapping"
        };
        let map_color = if running { DANGER } else { PRIMARY };
        self.draw_button(
            canvas,
            Rect::new(241, btn_y, 150, 42),
            map_label,
            map_color,
            map_color,
            TEXT,
            UiAction::ToggleMapping,
        );

        let rate_label = format!("Poll: {} Hz", self.poll_rate.hz());
        self.draw_button(
            canvas,
            Rect::new(403, btn_y, 122, 42),
            &rate_label,
            CARD_ALT,
            BORDER,
            TEXT,
            UiAction::CyclePollRate,
        );

        self.draw_button(
            canvas,
            Rect::new(537, btn_y, 145, 42),
            "Refresh Devices",
            CARD_ALT,
            BORDER,
            TEXT,
            UiAction::RefreshDevices,
        );

        let auto_label = if self.auto_attach_games {
            "Auto-Game: ON"
        } else {
            "Auto-Game: OFF"
        };
        let auto_fill = if self.auto_attach_games {
            SUCCESS_BG
        } else {
            CARD_ALT
        };
        let auto_border = if self.auto_attach_games {
            SUCCESS
        } else {
            BORDER
        };
        self.draw_button(
            canvas,
            Rect::new(694, btn_y, width - 718, 42),
            auto_label,
            auto_fill,
            auto_border,
            TEXT,
            UiAction::ToggleAutoAttach,
        );

        // Quick active-game status card at bottom of Devices tab
        let game_card = Rect::new(24, btn_y + 56, width - 48, 56);
        canvas.draw_round_rect(game_card, 10, Some(SURFACE), Some((BORDER, 1)));
        canvas.draw_text(
            Rect::new(40, btn_y + 64, width - 250, 20),
            &format!(
                "Detected PC Games: {}   |   Enabled Games: {}",
                self.discovered_games.len(),
                self.games.len()
            ),
            13,
            true,
            TEXT,
            TextAlign::Left,
        );
        canvas.draw_text(
            Rect::new(40, btn_y + 86, width - 250, 18),
            &self.active_game_banner,
            12,
            false,
            MUTED,
            TextAlign::Left,
        );
        self.draw_button(
            canvas,
            Rect::new(width - 204, btn_y + 66, 164, 36),
            "Manage Games ->",
            PRIMARY,
            PRIMARY_DARK,
            TEXT,
            UiAction::SwitchTab(ScreenTab::Games),
        );
    }

    fn paint_mapping_screen(&mut self, canvas: &mut Canvas<'_>, width: i32, height: i32) {
        let dev_info = self.selected_device_info();
        let dev_name = dev_info.as_ref().map(|d| d.name.as_str()).unwrap_or("None");

        canvas.draw_text(
            Rect::new(24, 68, width - 260, 26),
            &format!("Advanced Mapping Table — {dev_name}"),
            18,
            true,
            TEXT,
            TextAlign::Left,
        );
        canvas.draw_text(
            Rect::new(24, 94, width - 260, 18),
            "Click any row then press physical input (changes save & apply automatically).",
            12,
            false,
            MUTED,
            TextAlign::Left,
        );
        self.draw_button(
            canvas,
            Rect::new(width - 224, 70, 200, 34),
            "Guided Calibrate Wizard",
            WARNING,
            WARNING,
            BG,
            UiAction::StartGuidedWizard,
        );

        let left_w = 500;
        let table_rect = Rect::new(24, 118, left_w, height - 164);
        canvas.draw_round_rect(table_rect, 10, Some(CARD), Some((BORDER, 1)));

        canvas.draw_text(
            Rect::new(38, 122, 210, 20),
            "Xbox 360 Target",
            12,
            true,
            MUTED,
            TextAlign::Left,
        );
        canvas.draw_text(
            Rect::new(258, 122, 240, 20),
            "Physical Source (Click to Capture)",
            12,
            true,
            MUTED,
            TextAlign::Left,
        );
        canvas.draw_line(24, 144, 24 + left_w, 144, BORDER, 1);

        let mut row_y = 146;
        let row_h = 21;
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
                11,
                true,
                TEXT,
                TextAlign::Left,
            );

            let src_text = if is_capturing {
                "Waiting for input... (click to clear)".to_string()
            } else {
                self.describe_target_source(target)
            };
            let src_color = if is_capturing { WARNING } else { MUTED };
            canvas.draw_text(
                Rect::new(256, row_y, 250, row_h),
                &src_text,
                11,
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
            Rect::new(right_x, 118, right_w, 178),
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
            Rect::new(right_x, 308, right_w, 178),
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

        let btn_y = 502;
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
            "Reset Defaults",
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
            .selected_device_info()
            .map(|d| format!("{} ({})", d.name, d.status.label()))
            .unwrap_or_else(|| "No Controller".to_string());

        // Interactive Wizard / Click-to-Calibrate header banner
        let banner_rect = Rect::new(24, 66, width - 48, 60);
        if let Some(wiz) = self.wizard.clone() {
            let steps = MappingTarget::wizard_steps();
            let target = steps[wiz.step_index];
            canvas.draw_round_rect(banner_rect, 10, Some(WARNING_BG), Some((WARNING, 2)));
            let headline = if wiz.waiting_for_release {
                format!(
                    "STEP {}/{} — Release previous button/stick first...",
                    wiz.step_index + 1,
                    steps.len()
                )
            } else {
                format!(
                    "STEP {}/{} — LIT ON CONTROLLER: {}",
                    wiz.step_index + 1,
                    steps.len(),
                    target.prompt()
                )
            };
            canvas.draw_text(
                Rect::new(40, 74, width - 310, 24),
                &headline,
                14,
                true,
                WARNING,
                TextAlign::Left,
            );
            canvas.draw_text(
                Rect::new(40, 98, width - 310, 20),
                "The glowing amber control below shows what to press on your gamepad.",
                12,
                false,
                TEXT,
                TextAlign::Left,
            );
            self.draw_button(
                canvas,
                Rect::new(width - 252, 79, 104, 34),
                "Skip Step",
                CARD_ALT,
                WARNING,
                TEXT,
                UiAction::SkipWizardStep,
            );
            self.draw_button(
                canvas,
                Rect::new(width - 138, 79, 102, 34),
                "Finish",
                PRIMARY,
                PRIMARY_DARK,
                TEXT,
                UiAction::StopGuidedWizard,
            );
        } else if let Some(cap) = self.capturing.clone() {
            canvas.draw_round_rect(banner_rect, 10, Some(WARNING_BG), Some((WARNING, 2)));
            canvas.draw_text(
                Rect::new(40, 74, width - 220, 24),
                &format!("WAITING FOR INPUT -> {}", cap.target.prompt()),
                14,
                true,
                WARNING,
                TextAlign::Left,
            );
            canvas.draw_text(
                Rect::new(40, 98, width - 220, 20),
                &format!(
                    "Currently bound to: {}  (click glowing control again to unassign)",
                    self.describe_target_source(cap.target)
                ),
                12,
                false,
                TEXT,
                TextAlign::Left,
            );
            self.draw_button(
                canvas,
                Rect::new(width - 166, 79, 130, 34),
                "Cancel Capture",
                CARD_ALT,
                BORDER,
                TEXT,
                UiAction::StopGuidedWizard,
            );
        } else {
            canvas.draw_round_rect(banner_rect, 10, Some(CARD), Some((BORDER, 1)));
            canvas.draw_text(
                Rect::new(40, 72, width - 420, 24),
                "Interactive Controller Calibrate & Live Test",
                16,
                true,
                TEXT,
                TextAlign::Left,
            );
            canvas.draw_text(
                Rect::new(40, 96, width - 420, 20),
                &format!(
                    "Click ANY button/stick below to map it directly, or run Guided Calibrate! ({active_label})"
                ),
                12,
                false,
                MUTED,
                TextAlign::Left,
            );
            self.draw_button(
                canvas,
                Rect::new(width - 368, 79, 184, 34),
                "Start Guided Calibrate",
                WARNING,
                WARNING,
                BG,
                UiAction::StartGuidedWizard,
            );
            self.draw_button(
                canvas,
                Rect::new(width - 174, 79, 138, 34),
                "Zero Stick Center",
                CARD_ALT,
                BORDER,
                TEXT,
                UiAction::CalibrateCenter,
            );
        }

        // Triggers (LT / RT) — directly clickable!
        self.paint_trigger_bar(
            canvas,
            Rect::new(140, 138, 220, 34),
            "LT (Click to Map)",
            state.left_trigger,
            MappingTarget::LeftTrigger,
        );
        self.paint_trigger_bar(
            canvas,
            Rect::new(width - 360, 138, 220, 34),
            "RT (Click to Map)",
            state.right_trigger,
            MappingTarget::RightTrigger,
        );

        // Bumpers (LB / RB) — directly clickable!
        self.paint_interactive_pill(
            canvas,
            Rect::new(140, 180, 150, 28),
            "LB / L1",
            state.is_pressed(XboxButton::LeftShoulder),
            MappingTarget::Button(XboxButton::LeftShoulder),
        );
        self.paint_interactive_pill(
            canvas,
            Rect::new(width - 290, 180, 150, 28),
            "RB / R1",
            state.is_pressed(XboxButton::RightShoulder),
            MappingTarget::Button(XboxButton::RightShoulder),
        );

        // Controller main shell
        let shell = Rect::new(110, 216, width - 220, 314);
        canvas.draw_round_rect(shell, 42, Some(CARD), Some((BORDER, 2)));

        // Left Stick + clickable axis/L3 pills
        let ls_cx = shell.x + 135;
        let ls_cy = shell.y + 92;
        let ls_highlight = self.is_target_highlighted(MappingTarget::LeftX)
            || self.is_target_highlighted(MappingTarget::LeftY)
            || self.is_target_highlighted(MappingTarget::Button(XboxButton::LeftThumb));
        self.paint_stick_visual(
            canvas,
            ls_cx,
            ls_cy,
            46,
            state.thumb_lx,
            state.thumb_ly,
            state.is_pressed(XboxButton::LeftThumb),
            ls_highlight,
            "Left Stick",
            MappingTarget::LeftX,
        );
        self.paint_interactive_pill(
            canvas,
            Rect::new(ls_cx - 72, ls_cy + 66, 46, 22),
            "LX",
            false,
            MappingTarget::LeftX,
        );
        self.paint_interactive_pill(
            canvas,
            Rect::new(ls_cx - 22, ls_cy + 66, 46, 22),
            "LY",
            false,
            MappingTarget::LeftY,
        );
        self.paint_interactive_pill(
            canvas,
            Rect::new(ls_cx + 28, ls_cy + 66, 46, 22),
            "L3",
            state.is_pressed(XboxButton::LeftThumb),
            MappingTarget::Button(XboxButton::LeftThumb),
        );

        // D-Pad (8-way highlight & clickable U/D/L/R!)
        self.paint_dpad_visual(canvas, shell.x + 265, shell.y + 205, &state);

        // Center buttons: Back / Guide / Start — directly clickable!
        self.paint_interactive_pill(
            canvas,
            Rect::new(shell.x + shell.w / 2 - 102, shell.y + 82, 62, 26),
            "BACK",
            state.is_pressed(XboxButton::Back),
            MappingTarget::Button(XboxButton::Back),
        );
        let guide_active = state.is_pressed(XboxButton::Guide);
        let guide_lit = self.is_target_highlighted(MappingTarget::Button(XboxButton::Guide));
        let guide_rect = Rect::new(shell.x + shell.w / 2 - 22, shell.y + 72, 44, 44);
        canvas.draw_ellipse(
            guide_rect,
            Some(if guide_lit {
                WARNING
            } else if guide_active {
                SUCCESS
            } else {
                SURFACE
            }),
            Some((
                if guide_lit {
                    WARNING
                } else if guide_active {
                    SUCCESS
                } else {
                    BORDER
                },
                2,
            )),
        );
        canvas.draw_text(
            guide_rect,
            "XBOX",
            10,
            true,
            if guide_lit { BG } else { TEXT },
            TextAlign::Center,
        );
        self.hit_regions.push((
            guide_rect,
            UiAction::StartCapture(MappingTarget::Button(XboxButton::Guide)),
        ));
        self.paint_interactive_pill(
            canvas,
            Rect::new(shell.x + shell.w / 2 + 40, shell.y + 82, 62, 26),
            "START",
            state.is_pressed(XboxButton::Start),
            MappingTarget::Button(XboxButton::Start),
        );

        // Right Stick + clickable RX/RY/R3 pills
        let rs_cx = shell.x + shell.w - 265;
        let rs_cy = shell.y + 195;
        let rs_highlight = self.is_target_highlighted(MappingTarget::RightX)
            || self.is_target_highlighted(MappingTarget::RightY)
            || self.is_target_highlighted(MappingTarget::Button(XboxButton::RightThumb));
        self.paint_stick_visual(
            canvas,
            rs_cx,
            rs_cy,
            46,
            state.thumb_rx,
            state.thumb_ry,
            state.is_pressed(XboxButton::RightThumb),
            rs_highlight,
            "Right Stick",
            MappingTarget::RightX,
        );
        self.paint_interactive_pill(
            canvas,
            Rect::new(rs_cx - 72, rs_cy + 66, 46, 22),
            "RX",
            false,
            MappingTarget::RightX,
        );
        self.paint_interactive_pill(
            canvas,
            Rect::new(rs_cx - 22, rs_cy + 66, 46, 22),
            "RY",
            false,
            MappingTarget::RightY,
        );
        self.paint_interactive_pill(
            canvas,
            Rect::new(rs_cx + 28, rs_cy + 66, 46, 22),
            "R3",
            state.is_pressed(XboxButton::RightThumb),
            MappingTarget::Button(XboxButton::RightThumb),
        );

        // Face Buttons (A/B/X/Y) — directly clickable & glowing when capturing!
        let fx = shell.x + shell.w - 135;
        let fy = shell.y + 92;
        self.paint_face_button(
            canvas,
            fx,
            fy - 36,
            "Y",
            Color::new(234, 179, 8),
            state.is_pressed(XboxButton::Y),
            MappingTarget::Button(XboxButton::Y),
        );
        self.paint_face_button(
            canvas,
            fx + 36,
            fy,
            "B",
            Color::new(239, 68, 68),
            state.is_pressed(XboxButton::B),
            MappingTarget::Button(XboxButton::B),
        );
        self.paint_face_button(
            canvas,
            fx - 36,
            fy,
            "X",
            Color::new(59, 130, 246),
            state.is_pressed(XboxButton::X),
            MappingTarget::Button(XboxButton::X),
        );
        self.paint_face_button(
            canvas,
            fx,
            fy + 36,
            "A",
            Color::new(34, 197, 94),
            state.is_pressed(XboxButton::A),
            MappingTarget::Button(XboxButton::A),
        );

        // Numeric telemetry + raw input monitor strip
        let raw_btns: Vec<String> = self
            .latest_raw
            .buttons
            .iter()
            .enumerate()
            .filter_map(|(i, &pressed)| {
                if pressed {
                    Some(format!("B{}", i + 1))
                } else {
                    None
                }
            })
            .take(6)
            .collect();
        let raw_btn_str = if raw_btns.is_empty() {
            "none".to_string()
        } else {
            raw_btns.join(",")
        };

        let summary = Rect::new(24, 540, width - 48, 72);
        canvas.draw_round_rect(summary, 10, Some(SURFACE), Some((BORDER, 1)));
        let line1 = format!(
            "Xbox Out: Buttons=0x{:04X} | LT={:>3} RT={:>3} | L=({:>6},{:>6}) R=({:>6},{:>6})",
            state.buttons,
            state.left_trigger,
            state.right_trigger,
            state.thumb_lx,
            state.thumb_ly,
            state.thumb_rx,
            state.thumb_ry
        );
        let line2 = format!(
            "Raw DirectInput: Pressed=[{}] | X={} Y={} Z={} Rx={} Ry={} Rz={} | POV={}",
            raw_btn_str,
            self.latest_raw.axes[0],
            self.latest_raw.axes[1],
            self.latest_raw.axes[2],
            self.latest_raw.axes[3],
            self.latest_raw.axes[4],
            self.latest_raw.axes[5],
            self.latest_raw.povs[0]
        );
        canvas.draw_text(
            Rect::new(36, 548, width - 72, 22),
            &line1,
            12,
            true,
            TEXT,
            TextAlign::Center,
        );
        canvas.draw_text(
            Rect::new(36, 576, width - 72, 22),
            &line2,
            12,
            false,
            MUTED,
            TextAlign::Center,
        );
    }

    fn paint_trigger_bar(
        &mut self,
        canvas: &mut Canvas<'_>,
        rect: Rect,
        label: &str,
        value: u8,
        target: MappingTarget,
    ) {
        let lit = self.is_target_highlighted(target);
        let bg = if lit { WARNING_BG } else { SURFACE };
        let border = if lit { (WARNING, 2) } else { (BORDER, 1) };
        canvas.draw_round_rect(rect, 8, Some(bg), Some(border));
        let fill_w = ((rect.w - 4) * value as i32) / 255;
        if fill_w > 4 {
            canvas.draw_round_rect(
                Rect::new(rect.x + 2, rect.y + 2, fill_w, rect.h - 4),
                6,
                Some(if lit { WARNING } else { PRIMARY }),
                None,
            );
        }
        canvas.draw_text(
            rect,
            &format!("{label}: {value}/255"),
            12,
            true,
            if lit { WARNING } else { TEXT },
            TextAlign::Center,
        );
        self.hit_regions
            .push((rect, UiAction::StartCapture(target)));
    }

    fn paint_interactive_pill(
        &mut self,
        canvas: &mut Canvas<'_>,
        rect: Rect,
        label: &str,
        pressed: bool,
        target: MappingTarget,
    ) {
        let lit = self.is_target_highlighted(target);
        let fill = if lit {
            WARNING
        } else if pressed {
            PRIMARY
        } else {
            SURFACE
        };
        let border = if lit {
            (WARNING, 2)
        } else if pressed {
            (PRIMARY, 1)
        } else {
            (BORDER, 1)
        };
        let fg = if lit { BG } else { TEXT };
        canvas.draw_round_rect(rect, 8, Some(fill), Some(border));
        canvas.draw_text(rect, label, 11, true, fg, TextAlign::Center);
        self.hit_regions
            .push((rect, UiAction::StartCapture(target)));
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_stick_visual(
        &mut self,
        canvas: &mut Canvas<'_>,
        cx: i32,
        cy: i32,
        radius: i32,
        x_val: i16,
        y_val: i16,
        clicked: bool,
        highlighted: bool,
        label: &str,
        click_target: MappingTarget,
    ) {
        let well = Rect::new(cx - radius, cy - radius, radius * 2, radius * 2);
        let stroke = if highlighted {
            WARNING
        } else if clicked {
            PRIMARY
        } else {
            BORDER
        };
        let well_bg = if highlighted { WARNING_BG } else { SURFACE };
        canvas.draw_ellipse(
            well,
            Some(well_bg),
            Some((stroke, if highlighted || clicked { 3 } else { 2 })),
        );
        canvas.draw_line(cx - radius + 6, cy, cx + radius - 6, cy, BORDER, 1);
        canvas.draw_line(cx, cy - radius + 6, cx, cy + radius - 6, BORDER, 1);

        let travel = (radius - 13) as f32;
        let dx = ((x_val as f32) / 32768.0 * travel).round() as i32;
        let dy = (-(y_val as f32) / 32768.0 * travel).round() as i32;
        let dot_r = 12;
        let dot_color = if highlighted {
            WARNING
        } else if clicked {
            SUCCESS
        } else {
            PRIMARY
        };
        canvas.draw_ellipse(
            Rect::new(cx + dx - dot_r, cy + dy - dot_r, dot_r * 2, dot_r * 2),
            Some(dot_color),
            Some((TEXT, 1)),
        );

        canvas.draw_text(
            Rect::new(cx - 75, cy + radius + 3, 150, 16),
            &format!("{label} ({x_val}, {y_val})"),
            10,
            highlighted,
            if highlighted { WARNING } else { MUTED },
            TextAlign::Center,
        );
        self.hit_regions
            .push((well, UiAction::StartCapture(click_target)));
    }

    fn paint_dpad_visual(
        &mut self,
        canvas: &mut Canvas<'_>,
        cx: i32,
        cy: i32,
        state: &XboxGamepadState,
    ) {
        let arm = 24;
        let pad = 22;
        let up = state.is_pressed(XboxButton::DpadUp);
        let down = state.is_pressed(XboxButton::DpadDown);
        let left = state.is_pressed(XboxButton::DpadLeft);
        let right = state.is_pressed(XboxButton::DpadRight);

        let center_rect = Rect::new(cx - arm / 2, cy - arm / 2, arm, arm);
        canvas.draw_round_rect(center_rect, 4, Some(SURFACE), Some((BORDER, 1)));
        self.hit_regions
            .push((center_rect, UiAction::StartCapture(MappingTarget::DpadPov)));

        self.paint_interactive_pill(
            canvas,
            Rect::new(cx - arm / 2, cy - arm / 2 - pad, arm, pad),
            "U",
            up,
            MappingTarget::Button(XboxButton::DpadUp),
        );
        self.paint_interactive_pill(
            canvas,
            Rect::new(cx - arm / 2, cy + arm / 2, arm, pad),
            "D",
            down,
            MappingTarget::Button(XboxButton::DpadDown),
        );
        self.paint_interactive_pill(
            canvas,
            Rect::new(cx - arm / 2 - pad, cy - arm / 2, pad, arm),
            "L",
            left,
            MappingTarget::Button(XboxButton::DpadLeft),
        );
        self.paint_interactive_pill(
            canvas,
            Rect::new(cx + arm / 2, cy - arm / 2, pad, arm),
            "R",
            right,
            MappingTarget::Button(XboxButton::DpadRight),
        );
        canvas.draw_text(
            Rect::new(cx - 55, cy + arm / 2 + pad + 4, 110, 16),
            "D-Pad (Click)",
            10,
            false,
            MUTED,
            TextAlign::Center,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_face_button(
        &mut self,
        canvas: &mut Canvas<'_>,
        cx: i32,
        cy: i32,
        label: &str,
        color: Color,
        pressed: bool,
        target: MappingTarget,
    ) {
        let lit = self.is_target_highlighted(target);
        let r = if lit { 20 } else { 18 };
        let rect = Rect::new(cx - r, cy - r, r * 2, r * 2);
        let fill = if lit {
            WARNING
        } else if pressed {
            color
        } else {
            SURFACE
        };
        let stroke = if lit { (TEXT, 3) } else { (color, 2) };
        let text_color = if lit || pressed { BG } else { color };
        canvas.draw_ellipse(rect, Some(fill), Some(stroke));
        canvas.draw_text(rect, label, 14, true, text_color, TextAlign::Center);
        self.hit_regions
            .push((rect, UiAction::StartCapture(target)));
    }

    fn paint_games_screen(&mut self, canvas: &mut Canvas<'_>, width: i32) {
        canvas.draw_text(
            Rect::new(24, 68, 480, 26),
            "Automatic Game Detection & One-Click Enable",
            18,
            true,
            TEXT,
            TextAlign::Left,
        );

        let auto_label = if self.auto_attach_games {
            "Auto-Attach Active Game: ON"
        } else {
            "Auto-Attach Active Game: OFF"
        };
        let auto_fill = if self.auto_attach_games {
            SUCCESS_BG
        } else {
            CARD_ALT
        };
        let auto_border = if self.auto_attach_games {
            SUCCESS
        } else {
            BORDER
        };
        self.draw_button(
            canvas,
            Rect::new(width - 264, 68, 240, 32),
            auto_label,
            auto_fill,
            auto_border,
            TEXT,
            UiAction::ToggleAutoAttach,
        );

        let warn_rect = Rect::new(24, 106, width - 48, 56);
        canvas.draw_round_rect(warn_rect, 10, Some(WARNING_BG), Some((WARNING, 1)));
        canvas.draw_text_wrapped(
            Rect::new(38, 113, width - 76, 44),
            "No need to hunt for .exe folders! Detected Steam/PC games appear below with 1-click Enable, AND Auto-Attach hooks non-anti-cheat games when launched. Note: UWP/Game Pass unsupported; online anti-cheat may flag extra DLLs.",
            11,
            false,
            TEXT,
            TextAlign::Left,
        );

        // Section 1: Auto-Discovered Steam & Local Games
        canvas.draw_text(
            Rect::new(24, 172, 420, 22),
            &format!(
                "Auto-Detected Games on This PC ({})",
                self.discovered_games.len()
            ),
            14,
            true,
            TEXT,
            TextAlign::Left,
        );

        let mut y = 198;
        let discovered = self.discovered_games.clone();
        if discovered.is_empty() {
            let empty = Rect::new(24, y, width - 48, 52);
            canvas.draw_round_rect(empty, 10, Some(CARD), Some((BORDER, 1)));
            canvas.draw_text(
                Rect::new(40, y + 15, width - 80, 22),
                "No Steam library games found automatically. Launch any game with Auto-Attach ON or click 'Pick Game .exe...'.",
                12,
                false,
                MUTED,
                TextAlign::Left,
            );
            y += 60;
        } else {
            for (idx, disc) in discovered.iter().take(4).enumerate() {
                let enabled = self.is_folder_installed(&disc.folder_path).is_some();
                let row = Rect::new(24, y, width - 48, 58);
                let border_col = if enabled { SUCCESS } else { BORDER };
                canvas.draw_round_rect(row, 10, Some(CARD), Some((border_col, 1)));

                let ac_note = if disc.has_anticheat {
                    "  [Anti-Cheat Detected]"
                } else {
                    ""
                };
                canvas.draw_text(
                    Rect::new(40, y + 8, width - 250, 22),
                    &format!("{}  ({}){}", disc.name, disc.arch.as_str(), ac_note),
                    14,
                    true,
                    TEXT,
                    TextAlign::Left,
                );
                canvas.draw_text(
                    Rect::new(40, y + 32, width - 250, 18),
                    &disc.exe_path.display().to_string(),
                    11,
                    false,
                    MUTED,
                    TextAlign::Left,
                );

                let btn_rect = Rect::new(width - 190, y + 12, 150, 34);
                if enabled {
                    self.draw_button(
                        canvas,
                        btn_rect,
                        "ENABLED (Disable)",
                        SUCCESS_BG,
                        SUCCESS,
                        SUCCESS,
                        UiAction::ToggleDiscoveredGame(idx),
                    );
                } else {
                    self.draw_button(
                        canvas,
                        btn_rect,
                        "Enable Game",
                        PRIMARY,
                        PRIMARY_DARK,
                        TEXT,
                        UiAction::ToggleDiscoveredGame(idx),
                    );
                }
                y += 66;
            }
        }

        // Action row
        let btn_y = y + 6;
        self.draw_button(
            canvas,
            Rect::new(24, btn_y, 195, 38),
            "Enable All Detected",
            SUCCESS,
            SUCCESS,
            BG,
            UiAction::EnableAllDiscovered,
        );
        self.draw_button(
            canvas,
            Rect::new(231, btn_y, 145, 38),
            "Rescan PC Games",
            CARD_ALT,
            BORDER,
            TEXT,
            UiAction::RescanGames,
        );
        self.draw_button(
            canvas,
            Rect::new(388, btn_y, 185, 38),
            "Pick Custom Game .exe...",
            CARD_ALT,
            PRIMARY,
            TEXT,
            UiAction::PickGameExe,
        );
        if !self.games.is_empty() {
            self.draw_button(
                canvas,
                Rect::new(585, btn_y, 185, 38),
                "Disable Selected Below",
                CARD_ALT,
                DANGER,
                TEXT,
                UiAction::UninstallGame,
            );
        }

        // Custom / Active Installed Summary
        let sub_y = btn_y + 50;
        canvas.draw_text(
            Rect::new(24, sub_y, width - 48, 20),
            &format!(
                "Currently Enabled Game Folders ({}) — {}",
                self.games.len(),
                self.active_game_banner
            ),
            12,
            true,
            MUTED,
            TextAlign::Left,
        );

        let mut gy = sub_y + 24;
        let games = self.games.clone();
        for (idx, game) in games.iter().enumerate() {
            if gy + 42 > 616 {
                break;
            }
            let selected = idx == self.selected_game;
            let row = Rect::new(24, gy, width - 48, 38);
            canvas.draw_round_rect(
                row,
                8,
                Some(if selected { CARD_ALT } else { SURFACE }),
                Some((if selected { PRIMARY } else { BORDER }, 1)),
            );
            self.hit_regions.push((row, UiAction::SelectGame(idx)));
            canvas.draw_text(
                Rect::new(38, gy + 9, width - 320, 20),
                &format!("{} — {}", game.name, game.folder_path),
                12,
                selected,
                TEXT,
                TextAlign::Left,
            );
            canvas.draw_text(
                Rect::new(width - 270, gy + 9, 232, 20),
                &format!("{} | {}", game.arch, game.dll_name),
                11,
                true,
                SUCCESS,
                TextAlign::Right,
            );
            gy += 44;
        }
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
                if self.dinput8_ok { "Found" } else { "MISSING" },
                self.poll_rate.hz()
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
                    "Heartbeat OK (In-Game)"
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
        let devs = self.devices_list();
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
                self.ensure_mapper_started(window);
                let _ = self.poll_auto_attach_running_games();
                window.invalidate();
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

                if self.tick.is_multiple_of(30) && self.poll_auto_attach_running_games() {
                    needs_redraw = true;
                }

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
                        if self.tab == ScreenTab::Diag {
                            needs_redraw = true;
                        }
                    }
                }

                if self.tab == ScreenTab::Test || self.capturing.is_some() || self.wizard.is_some()
                {
                    let prev_raw = self.latest_raw.clone();
                    self.latest_raw = self.poll_selected_raw(window);
                    if self.tab == ScreenTab::Test && self.latest_raw != prev_raw {
                        needs_redraw = true;
                    }

                    // Step-by-step Guided Calibration Wizard handling
                    if let Some(wiz) = self.wizard.clone() {
                        let steps = MappingTarget::wizard_steps();
                        let target = steps[wiz.step_index];
                        if wiz.waiting_for_release {
                            if is_near_neutral(&wiz.baseline, &self.latest_raw)
                                && let Some(active_wiz) = &mut self.wizard
                            {
                                active_wiz.waiting_for_release = false;
                                active_wiz.baseline = self.latest_raw.clone();
                                self.status_message = format!(
                                    "Step {}/{}: {}",
                                    wiz.step_index + 1,
                                    steps.len(),
                                    target.prompt()
                                );
                                needs_redraw = true;
                            }
                        } else if let Some(src) = detect_physical_input_for(
                            &wiz.baseline,
                            &self.latest_raw,
                            target.expectation(),
                        ) {
                            let is_pov = matches!(src, PhysicalSource::Pov { .. });
                            if self.try_assign_captured_source(target, src) {
                                self.advance_wizard(is_pov);
                                needs_redraw = true;
                            }
                        }
                    } else if let Some(session) = self.capturing.clone() {
                        if let Some(src) = detect_physical_input_for(
                            &session.baseline,
                            &self.latest_raw,
                            session.target.expectation(),
                        ) {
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
        tray_tooltip: "PadBridge — Running".to_string(),
        timer_ms: 33,
    };
    run_window(config, PrototypeApp::new())
}
