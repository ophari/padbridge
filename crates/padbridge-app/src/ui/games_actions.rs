use std::path::Path;

use padbridge_core::games_store::load_games_list;
use padbridge_ffi::{
    WindowHandle, current_process_id, open_folder_in_explorer, pick_game_exe_dialog,
    scan_new_process_exe_paths,
};

use crate::installer::{
    discover_installed_games, has_anticheat_markers, install_to_game_target,
    is_auto_attachable_game_exe, uninstall_from_game_folder,
};
use crate::logger;
use crate::ui::actions::RuntimeHandle;
use crate::ui::screens::games::build_unified_games;
use crate::ui::state::AppState;

pub fn seed_initial_pids(rt: &mut RuntimeHandle) {
    let _ = scan_new_process_exe_paths(&mut rt.seen_pids);
}

pub fn rescan_games(state: &mut AppState, rt: &RuntimeHandle) {
    state.installed_games = load_games_list(&rt.games_list_path).unwrap_or_default();
    state.discovered_games = discover_installed_games();
    state.games_scroll = 0;
    state.status_message = format!(
        "Found {} games ({} active).",
        state.discovered_games.len(),
        state.installed_games.len()
    );
}

pub fn scroll_games(state: &mut AppState, delta: i32) {
    let total = build_unified_games(state).len();
    let max_scroll = total.saturating_sub(1);
    if delta < 0 {
        state.games_scroll = state
            .games_scroll
            .saturating_sub(delta.unsigned_abs() as usize);
    } else if delta > 0 {
        state.games_scroll = (state.games_scroll + delta as usize).min(max_scroll);
    }
}

pub fn add_custom_game(state: &mut AppState, rt: &RuntimeHandle, window: &WindowHandle) {
    let Some(exe) = pick_game_exe_dialog(window, "Select game executable (.exe)") else {
        return;
    };
    if let Some(folder) = exe.parent()
        && has_anticheat_markers(folder)
    {
        state.status_message =
            "Blocked: anti-cheat games are not enabled to keep your account safe.".to_string();
        return;
    }
    match install_to_game_target(&exe, &state.profile, &rt.games_list_path) {
        Ok(entry) => {
            state.installed_games = load_games_list(&rt.games_list_path).unwrap_or_default();
            state.status_message = format!("'{}' active — ready to play.", entry.name);
            logger::log_info(&format!(
                "Activated '{}' ({}) via custom .exe",
                entry.name, entry.arch
            ));
        }
        Err(err) => {
            logger::log_error(&format!("Custom game activation failed: {err}"));
            state.status_message = "Failed to enable this game.".to_string();
        }
    }
}

pub fn toggle_game_by_key(state: &mut AppState, rt: &RuntimeHandle, key: &str) {
    let rows = build_unified_games(state);
    let Some(row) = rows.into_iter().find(|r| r.key == key) else {
        return;
    };
    if row.bridged {
        let Some(entry) = state
            .installed_games
            .iter()
            .find(|e| e.folder_path.eq_ignore_ascii_case(&row.folder_path))
            .cloned()
        else {
            return;
        };
        match uninstall_from_game_folder(&entry, &rt.games_list_path) {
            Ok(_) => {
                state.installed_games = load_games_list(&rt.games_list_path).unwrap_or_default();
                state.status_message = format!("'{}' disabled.", entry.name);
                logger::log_info(&state.status_message);
            }
            Err(err) => {
                logger::log_error(&format!("Uninstall failed: {err}"));
                state.status_message = "Failed to disable game.".to_string();
            }
        }
    } else {
        if row.has_anticheat == Some(true) {
            state.status_message =
                format!("'{}' skipped: anti-cheat games are not enabled.", row.name);
            return;
        }
        let target = Path::new(&row.exe_path);
        match install_to_game_target(target, &state.profile, &rt.games_list_path) {
            Ok(entry) => {
                state.installed_games = load_games_list(&rt.games_list_path).unwrap_or_default();
                state.status_message = format!("'{}' active — ready to play.", entry.name);
                logger::log_info(&format!("Activated '{}' ({})", entry.name, entry.arch));
            }
            Err(err) => {
                logger::log_error(&format!("Enable game failed: {err}"));
                state.status_message = "Failed to enable game.".to_string();
            }
        }
    }
}

pub fn enable_all_games(state: &mut AppState, rt: &RuntimeHandle) {
    let mut enabled = 0usize;
    let mut skipped_ac = 0usize;
    let mut failed = 0usize;
    let discovered = state.discovered_games.clone();

    for game in &discovered {
        if game.has_anticheat {
            skipped_ac += 1;
            continue;
        }
        let folder_str = game.folder_path.to_string_lossy();
        let already = state
            .installed_games
            .iter()
            .any(|e| e.folder_path.eq_ignore_ascii_case(&folder_str));
        if already {
            continue;
        }
        match install_to_game_target(&game.exe_path, &state.profile, &rt.games_list_path) {
            Ok(_) => enabled += 1,
            Err(err) => {
                failed += 1;
                logger::log_error(&format!("Enable All failed for '{}': {err}", game.name));
            }
        }
    }

    state.installed_games = load_games_list(&rt.games_list_path).unwrap_or_default();
    state.status_message = format!(
        "Done: {enabled} game(s) enabled ({skipped_ac} anti-cheat skipped, {failed} failed)."
    );
}

pub fn disable_all_games(state: &mut AppState, rt: &RuntimeHandle) {
    let mut removed = 0usize;
    let mut failed = 0usize;
    let current = state.installed_games.clone();
    for entry in &current {
        match uninstall_from_game_folder(entry, &rt.games_list_path) {
            Ok(_) => removed += 1,
            Err(err) => {
                failed += 1;
                logger::log_error(&format!("Disable All failed for '{}': {err}", entry.name));
            }
        }
    }
    state.installed_games = load_games_list(&rt.games_list_path).unwrap_or_default();
    state.status_message = if failed == 0 {
        format!("{removed} game(s) disabled.")
    } else {
        format!("{removed} game(s) disabled ({failed} failed — check log).")
    };
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CleanupReport {
    pub removed: usize,
    pub locked_games: Vec<String>,
}

/// Removes all installed PadBridge files from game folders (used on exit and stale-session startup recovery)
/// so no third-party DLLs remain on disk while PadBridge is closed.
pub fn cleanup_all_installed_games(state: &mut AppState, rt: &RuntimeHandle) -> CleanupReport {
    let current = load_games_list(&rt.games_list_path)
        .ok()
        .filter(|list| !list.is_empty())
        .unwrap_or_else(|| state.installed_games.clone());
    if current.is_empty() {
        return CleanupReport::default();
    }
    let mut report = CleanupReport::default();
    for entry in &current {
        match uninstall_from_game_folder(entry, &rt.games_list_path) {
            Ok(_) => report.removed += 1,
            Err(err) => {
                report.locked_games.push(entry.name.clone());
                logger::log_error(&format!(
                    "Cleanup failed for '{}' (is the game still running?): {err}",
                    entry.name
                ));
            }
        }
    }
    state.installed_games = load_games_list(&rt.games_list_path).unwrap_or_default();
    logger::log_info(&format!(
        "Cleanup finished: {} game(s) cleaned, {} locked/failed.",
        report.removed,
        report.locked_games.len()
    ));
    report
}

pub fn open_game_folder(state: &mut AppState, folder: &str) {
    if open_folder_in_explorer(Path::new(folder)) {
        state.status_message = format!("Opened folder: {folder}");
    } else {
        state.status_message = format!("Could not open folder: {folder}");
    }
}

pub fn poll_auto_attach(state: &mut AppState, rt: &mut RuntimeHandle) -> bool {
    if !state.auto_attach {
        return false;
    }
    let own_pid = current_process_id();
    let newly_spawned = scan_new_process_exe_paths(&mut rt.seen_pids);
    let mut changed = false;

    for (pid, exe_path) in newly_spawned {
        if !is_auto_attachable_game_exe(&exe_path, own_pid, pid) {
            continue;
        }
        let Some(folder) = exe_path.parent() else {
            continue;
        };
        let exe_name = exe_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("game.exe")
            .to_string();
        state.last_active_exe = exe_name.clone();
        changed = true;

        if has_anticheat_markers(folder) {
            state.status_message = format!("'{exe_name}' skipped because it uses anti-cheat.");
            continue;
        }
        let folder_str = folder.to_string_lossy();
        let already = state
            .installed_games
            .iter()
            .any(|e| e.folder_path.eq_ignore_ascii_case(&folder_str));
        if already {
            continue;
        }
        match install_to_game_target(&exe_path, &state.profile, &rt.games_list_path) {
            Ok(entry) => {
                state.installed_games = load_games_list(&rt.games_list_path).unwrap_or_default();
                state.status_message = format!("'{}' auto-attached — ready to play!", entry.name);
                logger::log_info(&format!("Auto-Attached '{}' ({})", entry.name, entry.arch));
            }
            Err(err) => {
                logger::log_error(&format!("Auto-Attach failed for '{exe_name}': {err}"));
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use std::fs::{self, OpenOptions};
    use std::os::windows::fs::OpenOptionsExt;

    use padbridge_core::game::GameEntry;
    use padbridge_core::games_store::save_games_list;
    use padbridge_core::pe::PeArch;

    use super::*;
    use crate::installer::DiscoveredGame;

    #[test]
    fn disable_all_games_reports_partial_uninstall_failures() {
        let root = std::env::temp_dir().join(format!("padbridge_a9_dis_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let ok_dir = root.join("GameOk");
        let fail_dir = root.join("GameLocked");
        fs::create_dir_all(&ok_dir).unwrap();
        fs::create_dir_all(&fail_dir).unwrap();

        fs::write(ok_dir.join("xinput1_3.dll"), b"ok").unwrap();
        let locked = fail_dir.join("xinput1_3.dll");
        fs::write(&locked, b"locked").unwrap();
        let lock_handle = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&locked)
            .unwrap();

        let entries = vec![
            GameEntry {
                name: "GameOk".to_string(),
                folder_path: ok_dir.display().to_string(),
                exe_path: None,
                arch: "x64".to_string(),
                dll_name: "xinput1_3.dll".to_string(),
                installed_date: "2026-11-28".to_string(),
                installed_files: vec!["xinput1_3.dll".to_string()],
                has_anticheat: Some(false),
            },
            GameEntry {
                name: "GameLocked".to_string(),
                folder_path: fail_dir.display().to_string(),
                exe_path: None,
                arch: "x64".to_string(),
                dll_name: "xinput1_3.dll".to_string(),
                installed_date: "2026-11-28".to_string(),
                installed_files: vec!["xinput1_3.dll".to_string()],
                has_anticheat: Some(false),
            },
        ];

        let games_list = root.join("games.list");
        save_games_list(&games_list, &entries).unwrap();

        let mut state = AppState::new(root.join("profiles"), root.join("padbridge.log"));
        state.installed_games = entries;
        let mut rt = RuntimeHandle::new();
        rt.games_list_path = games_list;

        disable_all_games(&mut state, &rt);
        assert!(
            state.status_message.contains("1 game(s)") && state.status_message.contains("1 failed"),
            "unexpected status: {}",
            state.status_message
        );

        drop(lock_handle);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn toggle_and_enable_all_skip_anticheat_games() {
        let base =
            std::env::temp_dir().join(format!("padbridge_games_actions_ac_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let folder = base.join("OnlineGame");
        let exe = folder.join("game.exe");

        let mut state = AppState::new(base.join("profiles"), base.join("padbridge.log"));
        state.discovered_games = vec![DiscoveredGame {
            name: "OnlineGame".to_string(),
            folder_path: folder.clone(),
            exe_path: exe,
            arch: PeArch::X64,
            has_anticheat: true,
        }];
        let mut rt = RuntimeHandle::new();
        rt.games_list_path = base.join("games.list");

        let key = folder.to_string_lossy().to_ascii_lowercase();
        toggle_game_by_key(&mut state, &rt, &key);
        assert!(state.installed_games.is_empty());
        assert!(state.status_message.contains("anti-cheat"));

        enable_all_games(&mut state, &rt);
        assert!(state.installed_games.is_empty());
        assert!(state.status_message.contains("1 anti-cheat skipped"));

        state.auto_attach = false;
        assert!(!poll_auto_attach(&mut state, &mut rt));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn disable_all_removes_installed_game_entries() {
        let base = std::env::temp_dir().join(format!(
            "padbridge_games_actions_disable_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let game_dir = base.join("IndieGame");
        fs::create_dir_all(&game_dir).unwrap();
        let dll = game_dir.join("xinput1_4.dll");
        fs::write(&dll, b"proxy").unwrap();

        let entry = GameEntry {
            name: "IndieGame".to_string(),
            folder_path: game_dir.to_string_lossy().to_string(),
            exe_path: None,
            arch: "x64".to_string(),
            dll_name: "xinput1_4.dll".to_string(),
            installed_date: "2026-11-28".to_string(),
            installed_files: vec!["xinput1_4.dll".to_string()],
            has_anticheat: Some(false),
        };
        let games_list = base.join("games.list");
        save_games_list(&games_list, std::slice::from_ref(&entry)).unwrap();

        let mut state = AppState::new(base.join("profiles"), base.join("padbridge.log"));
        state.installed_games = vec![entry];
        let mut rt = RuntimeHandle::new();
        rt.games_list_path = games_list;

        disable_all_games(&mut state, &rt);
        assert!(state.installed_games.is_empty());
        assert!(!dll.exists());
        assert!(state.status_message.contains("1 game"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn cleanup_all_installed_games_removes_proxy_files_on_exit() {
        let base = std::env::temp_dir().join(format!(
            "padbridge_games_actions_exit_cleanup_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let game_dir = base.join("OfflineGame");
        fs::create_dir_all(&game_dir).unwrap();
        let dll = game_dir.join("xinput1_3.dll");
        let cfg = game_dir.join("padbridge.padbridge");
        fs::write(&dll, b"proxy").unwrap();
        fs::write(&cfg, b"cfg").unwrap();

        let entry = GameEntry {
            name: "OfflineGame".to_string(),
            folder_path: game_dir.to_string_lossy().to_string(),
            exe_path: None,
            arch: "x64".to_string(),
            dll_name: "xinput1_3.dll".to_string(),
            installed_date: "2026-11-30".to_string(),
            installed_files: vec![
                "xinput1_3.dll".to_string(),
                "padbridge.padbridge".to_string(),
            ],
            has_anticheat: Some(false),
        };
        let games_list = base.join("games.list");
        save_games_list(&games_list, std::slice::from_ref(&entry)).unwrap();

        let mut state = AppState::new(base.join("profiles"), base.join("padbridge.log"));
        state.installed_games = vec![entry];
        let mut rt = RuntimeHandle::new();
        rt.games_list_path = games_list;

        let report = cleanup_all_installed_games(&mut state, &rt);
        assert_eq!(report.removed, 1);
        assert!(report.locked_games.is_empty());
        assert!(state.installed_games.is_empty());
        assert!(!dll.exists());
        assert!(!cfg.exists());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn cleanup_reports_locked_game_names_and_cleans_after_unlock() {
        let base = std::env::temp_dir().join(format!(
            "padbridge_games_actions_locked_cleanup_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let game_dir = base.join("RunningGame");
        fs::create_dir_all(&game_dir).unwrap();
        let dll = game_dir.join("xinput1_4.dll");
        fs::write(&dll, b"proxy").unwrap();
        let lock_handle = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&dll)
            .unwrap();

        let entry = GameEntry {
            name: "RunningGame".to_string(),
            folder_path: game_dir.to_string_lossy().to_string(),
            exe_path: None,
            arch: "x64".to_string(),
            dll_name: "xinput1_4.dll".to_string(),
            installed_date: "2026-12-01".to_string(),
            installed_files: vec!["xinput1_4.dll".to_string()],
            has_anticheat: Some(false),
        };
        let games_list = base.join("games.list");
        save_games_list(&games_list, std::slice::from_ref(&entry)).unwrap();

        let mut state = AppState::new(base.join("profiles"), base.join("padbridge.log"));
        state.installed_games = vec![entry];
        let mut rt = RuntimeHandle::new();
        rt.games_list_path = games_list;

        let first = cleanup_all_installed_games(&mut state, &rt);
        assert_eq!(first.removed, 0);
        assert_eq!(first.locked_games, vec!["RunningGame".to_string()]);
        assert_eq!(state.installed_games.len(), 1);

        drop(lock_handle);
        let second = cleanup_all_installed_games(&mut state, &rt);
        assert_eq!(second.removed, 1);
        assert!(second.locked_games.is_empty());
        assert!(state.installed_games.is_empty());
        assert!(!dll.exists());

        let _ = fs::remove_dir_all(&base);
    }
}
