use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};

use padbridge_core::pe::{detect_exe_arch, is_uwp_game_folder};

const MAX_ANTICHEAT_SCAN_DEPTH: usize = 6;

const ANTICHEAT_MARKERS: &[&str] = &[
    "easyanticheat",
    "battleye",
    "eaanticheat",
    "vanguard",
    "vgk",
    "vgc",
    "xigncode",
    "gameguard",
    "nprotect",
    "ricochet",
    "faceit",
    "mhyprot",
    "hoyokprotect",
    "neac",
    "ace-base",
    "anticheat",
    "wellbia",
    "equ8",
    "punkbuster",
];

const IGNORED_EXES: &[&str] = &[
    "explorer.exe",
    "steam.exe",
    "steamwebhelper.exe",
    "steamservice.exe",
    "epicgameslauncher.exe",
    "eadesktop.exe",
    "eabackgroundservice.exe",
    "origin.exe",
    "galaxyclient.exe",
    "riotclientservices.exe",
    "riotclientux.exe",
    "battlenet.exe",
    "ubisoftconnect.exe",
    "upc.exe",
    "rockstarlauncher.exe",
    "socialclubhelper.exe",
    "hoyolauncher.exe",
    "spotify.exe",
    "telegram.exe",
    "slack.exe",
    "whatsapp.exe",
    "teams.exe",
    "zoom.exe",
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "code.exe",
    "antigravity.exe",
    "devenv.exe",
    "powershell.exe",
    "pwsh.exe",
    "cmd.exe",
    "conhost.exe",
    "windowsterminal.exe",
    "taskmgr.exe",
    "notepad.exe",
    "discord.exe",
    "obs64.exe",
    "padbridge.exe",
];

pub fn has_anticheat_markers(folder: &Path) -> bool {
    let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::new();
    queue.push_back((folder.to_path_buf(), 0));

    while let Some((dir, depth)) = queue.pop_front() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if ANTICHEAT_MARKERS.iter().any(|m| name.contains(m)) {
                return true;
            }
            if depth < MAX_ANTICHEAT_SCAN_DEPTH
                && let Ok(ft) = entry.file_type()
                && ft.is_dir()
            {
                queue.push_back((entry.path(), depth + 1));
            }
        }
    }
    false
}

pub fn is_auto_attachable_game_exe(exe_path: &Path, own_pid: u32, fg_pid: u32) -> bool {
    if own_pid == fg_pid || !exe_path.is_file() {
        return false;
    }
    let Some(folder) = exe_path.parent() else {
        return false;
    };
    if is_uwp_game_folder(folder) || has_anticheat_markers(folder) {
        return false;
    }

    let full_lower = exe_path.to_string_lossy().to_ascii_lowercase();
    if is_excluded_system_path(&full_lower) || is_ignored_executable(exe_path) {
        return false;
    }
    if detect_exe_arch(exe_path).is_err() {
        return false;
    }

    is_known_game_library_path(&full_lower) || has_game_engine_sibling_files(folder)
}

fn is_excluded_system_path(full_lower: &str) -> bool {
    full_lower.contains("\\windows\\")
        || full_lower.contains("\\windowsapps\\")
        || full_lower.contains("\\appdata\\")
        || full_lower.contains("\\programdata\\")
        || full_lower.contains("\\common files\\")
        || full_lower.contains("\\microsoft\\")
        || full_lower.contains("\\google\\chrome\\")
}

fn is_ignored_executable(exe_path: &Path) -> bool {
    let exe_name = exe_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    IGNORED_EXES.contains(&exe_name.as_str())
        || exe_name.starts_with("unins")
        || exe_name.contains("setup")
        || exe_name.contains("installer")
        || exe_name.contains("crash")
}

fn is_known_game_library_path(full_lower: &str) -> bool {
    full_lower.contains("\\steamapps\\common\\")
        || full_lower.contains("\\epic games\\")
        || full_lower.contains("\\gog games\\")
        || full_lower.contains("\\ea games\\")
        || full_lower.contains("\\ubisoft game launcher\\games\\")
        || full_lower.contains("\\games\\")
}

fn has_game_engine_sibling_files(folder: &Path) -> bool {
    let Ok(entries) = fs::read_dir(folder) else {
        return false;
    };
    for entry in entries.flatten() {
        let n = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if n == "steam_appid.txt"
            || n.starts_with("steam_api")
            || n.starts_with("eossdk-")
            || n == "unityplayer.dll"
            || n.starts_with("oo2core_")
            || n.starts_with("bink2")
            || n.starts_with("amd_ags_")
            || n.starts_with("nvngx_")
            || n.starts_with("engine.render.")
        {
            return true;
        }
    }
    false
}
