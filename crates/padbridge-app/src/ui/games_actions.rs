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
    state.status_message = format!(
        "Ditemukan {} game ({} aktif).",
        state.discovered_games.len(),
        state.installed_games.len()
    );
}

pub fn add_custom_game(state: &mut AppState, rt: &RuntimeHandle, window: &WindowHandle) {
    let Some(exe) = pick_game_exe_dialog(window, "Pilih file game (.exe)") else {
        return;
    };
    if let Some(folder) = exe.parent()
        && has_anticheat_markers(folder)
    {
        state.status_message =
            "Ditolak: game ber-anti-cheat tidak diaktifkan agar aman dari ban.".to_string();
        return;
    }
    match install_to_game_target(&exe, &state.profile, &rt.games_list_path) {
        Ok(entry) => {
            state.installed_games = load_games_list(&rt.games_list_path).unwrap_or_default();
            state.status_message = format!("'{}' aktif — siap main.", entry.name);
            logger::log_info(&format!(
                "Activated '{}' ({}) via custom .exe",
                entry.name, entry.arch
            ));
        }
        Err(err) => {
            logger::log_error(&format!("Custom game activation failed: {err}"));
            state.status_message = "Gagal mengaktifkan game ini.".to_string();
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
                state.status_message = format!("'{}' dinonaktifkan.", entry.name);
                logger::log_info(&state.status_message);
            }
            Err(err) => {
                logger::log_error(&format!("Uninstall failed: {err}"));
                state.status_message = "Gagal menonaktifkan game.".to_string();
            }
        }
    } else {
        if row.has_anticheat {
            state.status_message = format!(
                "'{}' dilewati: game ber-anti-cheat tidak diaktifkan.",
                row.name
            );
            return;
        }
        let target = Path::new(&row.exe_path);
        match install_to_game_target(target, &state.profile, &rt.games_list_path) {
            Ok(entry) => {
                state.installed_games = load_games_list(&rt.games_list_path).unwrap_or_default();
                state.status_message = format!("'{}' aktif — siap main.", entry.name);
                logger::log_info(&format!("Activated '{}' ({})", entry.name, entry.arch));
            }
            Err(err) => {
                logger::log_error(&format!("Enable game failed: {err}"));
                state.status_message = "Gagal mengaktifkan game.".to_string();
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
        "Enable All complete: {enabled} newly bridged ({skipped_ac} anti-cheat skipped, {failed} failed)."
    );
}

pub fn disable_all_games(state: &mut AppState, rt: &RuntimeHandle) {
    let mut removed = 0usize;
    let current = state.installed_games.clone();
    for entry in &current {
        if uninstall_from_game_folder(entry, &rt.games_list_path).is_ok() {
            removed += 1;
        }
    }
    state.installed_games = load_games_list(&rt.games_list_path).unwrap_or_default();
    state.status_message = format!("Disabled PadBridge on {removed} game(s).");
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
            state.status_message = format!("'{exe_name}' dilewati karena memakai anti-cheat.");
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
                state.status_message = format!("'{}' otomatis tersambung — siap main!", entry.name);
                logger::log_info(&format!("Auto-Attached '{}' ({})", entry.name, entry.arch));
            }
            Err(err) => {
                logger::log_error(&format!("Auto-Attach failed for '{exe_name}': {err}"));
            }
        }
    }
    changed
}
