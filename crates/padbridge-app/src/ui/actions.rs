use std::collections::HashSet;
use std::path::PathBuf;

use padbridge_core::calibration::DeviceCalibration;
use padbridge_core::config::{profile_filename_for_device, save_profile_file};
use padbridge_core::games_store::load_games_list;
use padbridge_core::mapping::{MappingProfile, map_input};
use padbridge_core::state::{DeviceInfo, DeviceStatus};
use padbridge_ffi::WindowHandle;
use padbridge_input::{DirectInputManager, PollRate};
use padbridge_xinput::XInputGamepad;

use crate::installer::{
    default_games_list_path, discover_installed_games, sync_profile_to_installed_games,
};
use crate::logger;
use crate::mapper::{MapperService, MapperTelemetry, resolve_profile_for_device};
use crate::ui::capture::{self, CaptureOutcome};
use crate::ui::games_actions;
use crate::ui::state::{AppState, ScreenTab, UiAction};

pub struct RuntimeHandle {
    pub mapper: Option<MapperService>,
    pub fallback_input: Option<DirectInputManager>,
    pub active_profile_path: Option<PathBuf>,
    pub games_list_path: PathBuf,
    pub seen_pids: HashSet<u32>,
    pub auto_centered_guids: HashSet<String>,
    pub tick: u64,
}

impl RuntimeHandle {
    pub fn new() -> Self {
        Self {
            mapper: None,
            fallback_input: None,
            active_profile_path: None,
            games_list_path: default_games_list_path(),
            seen_pids: HashSet::new(),
            auto_centered_guids: HashSet::new(),
            tick: 0,
        }
    }

    pub fn is_mapper_running(&self) -> bool {
        self.mapper.as_ref().is_some_and(MapperService::is_running)
    }

    pub fn stop_mapper(&mut self) {
        if let Some(svc) = self.mapper.take() {
            svc.stop();
        }
    }
}

pub fn init_runtime(state: &mut AppState, rt: &mut RuntimeHandle, window: &WindowHandle) {
    state.installed_games = load_games_list(&rt.games_list_path).unwrap_or_default();
    let stale_cleanup = games_actions::cleanup_all_installed_games(state, rt);
    state.discovered_games = discover_installed_games();
    games_actions::seed_initial_pids(rt);
    ensure_mapper_started(state, rt, window);
    sync_devices_from_runtime(state, rt);
    let _ = load_profile_for_selected_device(state, rt);
    auto_center_new_devices(state, rt);
    if stale_cleanup.removed > 0 {
        state.status_message = format!(
            "Cleaned leftover files from {} previous game(s).",
            stale_cleanup.removed
        );
    }
}

pub fn tick_runtime(state: &mut AppState, rt: &mut RuntimeHandle, window: &WindowHandle) -> bool {
    rt.tick = rt.tick.wrapping_add(1);
    let mut needs_repaint = false;

    if let Some(svc) = &rt.mapper {
        if svc.is_running() {
            state.mapper_running = true;
            state.telemetry = svc.telemetry();
            let raw = svc.raw_state(state.selected_device);
            if raw != state.raw_state {
                let xbox = map_input(&raw, &state.profile);
                state.raw_state = raw;
                state.mapped_state = XInputGamepad::from(&xbox);
                needs_repaint = true;
            }
            if rt.tick.is_multiple_of(20) {
                let latest = svc.devices();
                if latest != state.devices {
                    state.devices = latest;
                    if state.selected_device >= state.devices.len() && !state.devices.is_empty() {
                        state.selected_device = 0;
                    }
                    let _ = load_profile_for_selected_device(state, rt);
                    auto_center_new_devices(state, rt);
                    needs_repaint = true;
                }
            }
        } else {
            state.mapper_running = false;
            state.telemetry = MapperTelemetry::default();
            needs_repaint = true;
        }
    } else if state.tab == ScreenTab::Calibrate || state.active_target().is_some() {
        let mgr = rt.fallback_input.get_or_insert_with(|| {
            let mut m = DirectInputManager::new();
            let _ = m.refresh_devices(Some(window));
            m
        });
        let raw = mgr.poll_device(state.selected_device, Some(window));
        if raw != state.raw_state {
            let xbox = map_input(&raw, &state.profile);
            state.raw_state = raw;
            state.mapped_state = XInputGamepad::from(&xbox);
            needs_repaint = true;
        }
    }

    if state.active_target().is_some() {
        let raw_snapshot = state.raw_state.clone();
        match capture::poll_capture(state, &raw_snapshot) {
            CaptureOutcome::Idle => {}
            CaptureOutcome::Updated(_) => {
                persist_profile_with_status(state, rt, None, "Captured, but save failed");
                needs_repaint = true;
            }
            CaptureOutcome::WizardFinished => {
                persist_profile_with_status(
                    state,
                    rt,
                    Some("Guided Calibration complete and saved."),
                    "Calibration complete, but save failed",
                );
                needs_repaint = true;
            }
        }
    }

    if rt.tick.is_multiple_of(25) && games_actions::poll_auto_attach(state, rt) {
        needs_repaint = true;
    }

    needs_repaint
}

fn select_device_action(state: &mut AppState, rt: &mut RuntimeHandle, idx: usize) {
    if idx < state.devices.len() {
        state.selected_device = idx;
        let note = load_profile_for_selected_device(state, rt);
        state.status_message =
            note.unwrap_or_else(|| format!("Selected controller: {}", state.active_device_name()));
    }
}

fn toggle_device_slot_action(state: &mut AppState, idx: usize) {
    if !state.disabled_slots.remove(&idx) {
        state.disabled_slots.insert(idx);
        state.status_message = format!("Player {} paused", idx + 1);
    } else {
        state.status_message = format!("Player {} active", idx + 1);
    }
}

fn handle_profile_action(state: &mut AppState, rt: &mut RuntimeHandle, action: UiAction) {
    match action {
        UiAction::AdjustStick { left, param, delta } => {
            apply_stick_adjustment(state, rt, left, param, delta);
        }
        UiAction::SaveProfile => match persist_and_sync_profile(state, rt) {
            Ok(_) => state.status_message = "Controller settings saved.".to_string(),
            Err(err) => {
                logger::log_error(&format!("Save profile error: {err}"));
                state.status_message = "Failed to save controller settings.".to_string();
            }
        },
        UiAction::ReloadProfile => {
            let note = load_profile_for_selected_device(state, rt);
            state.status_message =
                note.unwrap_or_else(|| "Controller settings reloaded.".to_string());
        }
        UiAction::ResetProfile => {
            state.profile = state
                .devices
                .get(state.selected_device)
                .map(MappingProfile::for_device)
                .unwrap_or_else(MappingProfile::default_generic);
            persist_profile_with_status(
                state,
                rt,
                Some("Controller settings reset to defaults."),
                "Failed to save settings",
            );
        }
        _ => {}
    }
}

pub fn handle_action(
    state: &mut AppState,
    rt: &mut RuntimeHandle,
    action: UiAction,
    window: &WindowHandle,
) {
    match action {
        UiAction::SelectTab(tab) => state.tab = tab,
        UiAction::HideToTray => {
            window.hide();
            state.status_message = "Hidden to tray".to_string();
        }
        UiAction::RefreshDevices => refresh_devices(state, rt, window),
        UiAction::SelectDevice(idx) => select_device_action(state, rt, idx),
        UiAction::ToggleDeviceSlot(idx) => toggle_device_slot_action(state, idx),
        UiAction::ToggleMapper => toggle_mapper(state, rt, window),
        UiAction::CyclePollRate => cycle_poll_rate(state, rt, window),
        UiAction::ZeroStickCenter => zero_stick_center(state, rt, window),
        UiAction::StartWizard => {
            state.tab = ScreenTab::Calibrate;
            capture::start_wizard(state);
        }
        UiAction::WizardSkip => {
            if capture::skip_wizard_step(state) {
                persist_profile_with_status(
                    state,
                    rt,
                    Some("Guide complete and saved."),
                    "Guide complete, but save failed",
                );
            }
        }
        UiAction::WizardFinish => {
            capture::finish_wizard(state);
            persist_profile_with_status(
                state,
                rt,
                Some("Guide complete and saved."),
                "Guide complete, but save failed",
            );
        }
        UiAction::BeginCapture(target) => capture::start_single_capture(state, target),
        UiAction::CancelCapture => capture::cancel_capture(state),
        UiAction::SetMappingPage(p) => state.mapping_page = p.min(1),
        act @ (UiAction::AdjustStick { .. }
        | UiAction::SaveProfile
        | UiAction::ReloadProfile
        | UiAction::ResetProfile) => handle_profile_action(state, rt, act),
        UiAction::DismissGamesAlert => state.show_games_alert = false,
        UiAction::ToggleAutoAttach => {
            state.auto_attach = !state.auto_attach;
            state.status_message = if state.auto_attach {
                "Auto-attach games enabled".to_string()
            } else {
                "Auto-attach games paused".to_string()
            };
        }
        UiAction::ToggleGameDetails(key) => {
            if !state.expanded_games.remove(&key) {
                state.expanded_games.insert(key);
            }
        }
        UiAction::RescanGames => games_actions::rescan_games(state, rt),
        UiAction::AddCustomGame => games_actions::add_custom_game(state, rt, window),
        UiAction::ScrollGames(delta) => games_actions::scroll_games(state, delta),
        UiAction::EnableAllGames => games_actions::enable_all_games(state, rt),
        UiAction::DisableAllGames => games_actions::disable_all_games(state, rt),
        UiAction::ToggleGameByKey(key) => games_actions::toggle_game_by_key(state, rt, &key),
        UiAction::OpenGameFolder(folder) => games_actions::open_game_folder(state, &folder),
    }
    window.invalidate();
}

pub fn ensure_mapper_started(state: &mut AppState, rt: &mut RuntimeHandle, window: &WindowHandle) {
    if rt.is_mapper_running() {
        return;
    }
    rt.fallback_input = None;
    let rate = state.poll_rate;
    match MapperService::start(state.profiles_dir.clone(), rate, None) {
        Ok(svc) => {
            state.telemetry = svc.telemetry();
            state.devices = svc.devices();
            state.mapper_running = true;
            let connected = state
                .devices
                .iter()
                .filter(|d| d.status == DeviceStatus::Connected)
                .count();
            rt.mapper = Some(svc);
            state.status_message = if connected > 0 {
                format!("Ready to play ({connected} controller(s) connected)")
            } else {
                "Plug in your controller".to_string()
            };
            window.set_tray_tooltip("PadBridge — Ready to play");
        }
        Err(err) => {
            state.mapper_running = false;
            logger::log_error(&format!("Failed to start mapper: {err}"));
            state.status_message = "Controller not detected".to_string();
        }
    }
}

pub fn toggle_mapper(state: &mut AppState, rt: &mut RuntimeHandle, window: &WindowHandle) {
    if rt.is_mapper_running() {
        rt.stop_mapper();
        state.mapper_running = false;
        state.telemetry = MapperTelemetry::default();
        state.status_message = "PadBridge paused.".to_string();
        window.set_tray_tooltip("PadBridge — Paused");
    } else {
        ensure_mapper_started(state, rt, window);
        let _ = load_profile_for_selected_device(state, rt);
    }
}

fn sync_devices_from_runtime(state: &mut AppState, rt: &RuntimeHandle) {
    if let Some(svc) = &rt.mapper
        && svc.is_running()
    {
        state.devices = svc.devices();
    } else if let Some(mgr) = &rt.fallback_input {
        state.devices = mgr.devices();
    }
    if state.selected_device >= state.devices.len() && !state.devices.is_empty() {
        state.selected_device = 0;
    }
}

fn refresh_devices(state: &mut AppState, rt: &mut RuntimeHandle, window: &WindowHandle) {
    if let Some(svc) = &rt.mapper
        && svc.is_running()
    {
        svc.request_refresh();
        state.devices = svc.devices();
        let connected = state
            .devices
            .iter()
            .filter(|d| d.status == DeviceStatus::Connected)
            .count();
        state.status_message = if connected > 0 {
            format!("Ready to play ({connected} controller(s) connected)")
        } else {
            "Plug in your controller".to_string()
        };
        return;
    }
    let mgr = rt
        .fallback_input
        .get_or_insert_with(DirectInputManager::new);
    match mgr.refresh_devices(Some(window)) {
        Ok(sum) => {
            state.devices = mgr.devices();
            state.status_message = if sum.total_connected > 0 {
                format!(
                    "Ready to play ({} controller(s) connected)",
                    sum.total_connected
                )
            } else {
                "Plug in your controller".to_string()
            };
        }
        Err(err) => {
            logger::log_error(&format!("Device scan error: {err}"));
            state.status_message = "Controller not detected".to_string();
        }
    }
}

fn cycle_poll_rate(state: &mut AppState, rt: &mut RuntimeHandle, window: &WindowHandle) {
    state.poll_rate = match state.poll_rate {
        PollRate::Hz125 => PollRate::Hz250,
        PollRate::Hz250 => PollRate::Hz500,
        PollRate::Hz500 => PollRate::Hz1000,
        PollRate::Hz1000 => PollRate::Hz125,
    };
    state.profile.poll_hz = state.poll_rate.hz();
    if let Some(svc) = &rt.mapper {
        svc.update_poll_rate(state.poll_rate);
    }
    if let Some(mgr) = &mut rt.fallback_input {
        mgr.set_poll_rate(state.poll_rate);
    }
    window.set_tray_tooltip("PadBridge — Ready to play");
    state.status_message = "Controller settings updated.".to_string();
}

fn zero_stick_center(state: &mut AppState, rt: &mut RuntimeHandle, window: &WindowHandle) {
    let ok = if let Some(svc) = &rt.mapper
        && svc.is_running()
    {
        if let Some(cal) = svc.calibrate_center(state.selected_device) {
            state.profile.calibration = cal;
            svc.update_profile(state.profile.clone());
            true
        } else {
            false
        }
    } else {
        let mgr = rt
            .fallback_input
            .get_or_insert_with(DirectInputManager::new);
        let _ = mgr.refresh_devices(Some(window));
        if mgr.calibrate_center(state.selected_device) {
            if let Some(cal) = mgr.calibration(state.selected_device) {
                state.profile.calibration = cal;
            }
            true
        } else {
            false
        }
    };
    if ok {
        persist_profile_with_status(
            state,
            rt,
            Some("Stick center adjusted and saved."),
            "Stick center adjusted, but save failed",
        );
    } else {
        state.status_message = "No controller connected.".to_string();
    }
}

fn persist_profile_with_status(
    state: &mut AppState,
    rt: &mut RuntimeHandle,
    ok_status: Option<&str>,
    err_prefix: &str,
) {
    match persist_and_sync_profile(state, rt) {
        Ok(_) => {
            if let Some(msg) = ok_status {
                state.status_message = msg.to_string();
            }
        }
        Err(err) => {
            logger::log_error(&format!("{err_prefix}: {err}"));
            state.status_message = format!("{err_prefix}: {err}");
        }
    }
}

pub fn persist_and_sync_profile(
    state: &mut AppState,
    rt: &mut RuntimeHandle,
) -> Result<PathBuf, String> {
    let path = if let Some(dev) = state.devices.get(state.selected_device) {
        state.profile.device_name = dev.name.clone();
        state.profile.device_vid = dev.vid;
        state.profile.device_pid = dev.pid;
        state.profile.device_guid = dev.guid.clone();
        rt.active_profile_path
            .clone()
            .unwrap_or_else(|| state.profiles_dir.join(profile_filename_for_device(dev)))
    } else {
        state.profiles_dir.join("default.padbridge")
    };
    save_profile_file(&path, &state.profile).map_err(|e| e.to_string())?;
    rt.active_profile_path = Some(path.clone());
    state.profile_dirty = false;
    if let Some(svc) = &rt.mapper {
        svc.update_profile(state.profile.clone());
    }
    let _ = sync_profile_to_installed_games(&state.profile, &rt.games_list_path);
    Ok(path)
}

pub fn load_profile_for_selected_device(
    state: &mut AppState,
    rt: &mut RuntimeHandle,
) -> Option<String> {
    let dev: &DeviceInfo = state.devices.get(state.selected_device)?;
    let resolved = resolve_profile_for_device(&state.profiles_dir, dev, None);
    let warn_note = if resolved.warnings.is_empty() {
        String::new()
    } else {
        format!(
            " ({} corrupted setting(s) skipped — check log)",
            resolved.warnings.len()
        )
    };
    state.profile = resolved.profile;
    state.profile_dirty = false;

    if let Some(path) = resolved.path {
        state.poll_rate = match state.profile.poll_hz {
            125 => PollRate::Hz125,
            500 => PollRate::Hz500,
            1000 => PollRate::Hz1000,
            _ => PollRate::Hz250,
        };
        rt.active_profile_path = Some(path.clone());
        if let Some(svc) = &rt.mapper {
            svc.update_poll_rate(state.poll_rate);
            svc.update_profile(state.profile.clone());
        }
        Some(format!("Controller settings loaded.{warn_note}"))
    } else {
        rt.active_profile_path = Some(state.profiles_dir.join(profile_filename_for_device(dev)));
        if let Some(svc) = &rt.mapper {
            svc.update_profile(state.profile.clone());
        }
        if warn_note.is_empty() {
            None
        } else {
            Some(format!("Using default settings.{warn_note}"))
        }
    }
}

pub fn apply_stick_adjustment(
    state: &mut AppState,
    rt: &mut RuntimeHandle,
    left: bool,
    param: crate::ui::state::StickParam,
    delta: i32,
) {
    capture::adjust_stick(&mut state.profile, left, param, delta);
    match persist_and_sync_profile(state, rt) {
        Ok(_) => state.status_message = "Controller settings auto-saved.".to_string(),
        Err(err) => {
            logger::log_error(&format!("Auto-save stick settings failed: {err}"));
            state.status_message = format!("Failed to save settings: {err}");
        }
    }
}

fn auto_center_new_devices(state: &mut AppState, rt: &mut RuntimeHandle) {
    let Some(dev) = state.devices.get(state.selected_device) else {
        return;
    };
    if dev.status != DeviceStatus::Connected || dev.guid.is_empty() {
        return;
    }
    let key = dev.guid.to_ascii_lowercase();
    if !rt.auto_centered_guids.insert(key) {
        return;
    }
    if state.profile.calibration != DeviceCalibration::default() {
        return;
    }
    if let Some(svc) = &rt.mapper
        && svc.is_running()
        && let Some(cal) = svc.calibrate_center(state.selected_device)
    {
        state.profile.calibration = cal;
        let _ = persist_and_sync_profile(state, rt);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use padbridge_core::mapping::PhysicalSource;
    use padbridge_core::state::XboxButton;

    use crate::ui::state::StickParam;

    use super::*;

    #[test]
    fn stick_adjustment_auto_saves_and_persists_after_restart() {
        let base =
            std::env::temp_dir().join(format!("padbridge_b5_autosave_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let profiles_dir = base.join("profiles");

        let dev = DeviceInfo {
            id: "dinput-1".to_string(),
            name: "Twin USB Gamepad".to_string(),
            vid: 0x0810,
            pid: 0x0001,
            guid: "{11111111-2222-3333-4444-555555555555}".to_string(),
            button_count: 12,
            axis_count: 4,
            pov_count: 1,
            supports_ff: false,
            status: DeviceStatus::Connected,
        };

        let mut state = AppState::new(profiles_dir.clone(), base.join("padbridge.log"));
        state.devices = vec![dev.clone()];
        let mut rt = RuntimeHandle::new();
        rt.games_list_path = base.join("games.list");

        apply_stick_adjustment(&mut state, &mut rt, true, StickParam::InvertX, 0);
        assert!(state.profile.left_stick.invert_x);
        assert!(!state.profile_dirty);

        // Simulate app restart with fresh AppState + RuntimeHandle
        let mut restarted = AppState::new(profiles_dir, base.join("padbridge.log"));
        restarted.devices = vec![dev];
        let mut restarted_rt = RuntimeHandle::new();
        restarted_rt.games_list_path = base.join("games.list");
        let loaded = load_profile_for_selected_device(&mut restarted, &mut restarted_rt);
        assert!(loaded.is_some());
        assert!(restarted.profile.left_stick.invert_x);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn persist_profile_with_status_reports_failure_instead_of_claiming_saved() {
        let root = std::env::temp_dir().join(format!("padbridge_a9_save_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        let blocker_file = root.join("not_a_dir");
        fs::write(&blocker_file, b"block").unwrap();

        let mut state = AppState::new(blocker_file.clone(), root.join("padbridge.log"));
        let mut rt = RuntimeHandle::new();
        rt.games_list_path = root.join("games.list");

        persist_profile_with_status(
            &mut state,
            &mut rt,
            Some("Guided Calibration finished and saved."),
            "Calibration finished, but save failed",
        );
        assert!(
            state
                .status_message
                .starts_with("Calibration finished, but save failed:")
        );
        assert!(!state.status_message.contains("and saved"));

        state.profiles_dir = root.join("profiles");
        persist_profile_with_status(
            &mut state,
            &mut rt,
            Some("Guided Calibration finished and saved."),
            "Calibration finished, but save failed",
        );
        assert_eq!(
            state.status_message,
            "Guided Calibration finished and saved."
        );

        let _ = fs::remove_dir_all(&root);
    }

    fn sample_device() -> DeviceInfo {
        DeviceInfo {
            id: "dinput-1".to_string(),
            name: "Twin USB Gamepad".to_string(),
            vid: 0x0810,
            pid: 0x0001,
            guid: "{11111111-2222-3333-4444-555555555555}".to_string(),
            button_count: 12,
            axis_count: 4,
            pov_count: 1,
            supports_ff: false,
            status: DeviceStatus::Connected,
        }
    }

    #[test]
    fn persist_and_reload_profile_round_trips_poll_rate_and_bindings() {
        let base =
            std::env::temp_dir().join(format!("padbridge_actions_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let profiles_dir = base.join("profiles");

        let mut state = AppState::new(profiles_dir.clone(), base.join("padbridge.log"));
        state.devices = vec![sample_device()];
        state.profile.poll_hz = 500;
        state
            .profile
            .buttons
            .insert(XboxButton::A, PhysicalSource::Button(7));
        state.profile_dirty = true;

        let mut rt = RuntimeHandle::new();
        rt.games_list_path = base.join("games.list");

        let saved_path = persist_and_sync_profile(&mut state, &mut rt).unwrap();
        assert!(saved_path.exists());
        assert!(!state.profile_dirty);
        assert_eq!(rt.active_profile_path.as_ref(), Some(&saved_path));

        state.profile = MappingProfile::default_generic();
        state.poll_rate = PollRate::Hz125;
        let note = load_profile_for_selected_device(&mut state, &mut rt);
        assert!(note.is_some());
        assert_eq!(state.poll_rate, PollRate::Hz500);
        assert_eq!(
            state.profile.buttons.get(&XboxButton::A),
            Some(&PhysicalSource::Button(7))
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn load_profile_falls_back_to_device_default_when_missing() {
        let base =
            std::env::temp_dir().join(format!("padbridge_actions_default_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);

        let mut state = AppState::new(base.join("profiles"), base.join("padbridge.log"));
        state.devices = vec![sample_device()];
        state.selected_device = 5;
        let mut rt = RuntimeHandle::new();
        sync_devices_from_runtime(&mut state, &rt);
        assert_eq!(state.selected_device, 0);

        let note = load_profile_for_selected_device(&mut state, &mut rt);
        assert!(note.is_none());
        assert_eq!(state.profile.device_vid, 0x0810);
        assert!(rt.active_profile_path.is_some());

        let _ = fs::remove_dir_all(&base);
    }
}
