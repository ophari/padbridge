mod auto_attach;
mod discovery;
mod locate;

#[cfg(test)]
mod tests;

use std::fs;
use std::path::{Path, PathBuf};

use padbridge_core::config::save_profile_file;
use padbridge_core::game::GameEntry;
use padbridge_core::games_store::{load_games_list, save_games_list};
use padbridge_core::mapping::MappingProfile;
use padbridge_core::pe::{PeArch, detect_exe_arch, is_uwp_game_folder};
use padbridge_ffi::today_iso_date;

pub use auto_attach::{has_anticheat_markers, is_auto_attachable_game_exe};
pub use discovery::{DiscoveredGame, discover_installed_games};
pub use locate::{default_games_list_path, find_primary_exe, find_proxy_dll};

pub const DEFAULT_PROXY_DLL_NAME: &str = "xinput1_3.dll";
pub const ALL_PROXY_DLL_NAMES: [&str; 3] = ["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"];

pub struct ProxyInstallRequest<'a> {
    pub folder: &'a Path,
    pub exe_path: &'a Path,
    pub arch: PeArch,
    pub active_profile: &'a MappingProfile,
    pub games_list_path: &'a Path,
    pub installed_date: &'a str,
}

pub fn install_to_game_target(
    folder_or_exe: &Path,
    active_profile: &MappingProfile,
    games_list_path: &Path,
) -> Result<GameEntry, String> {
    let (folder, exe_path) = resolve_folder_and_exe(folder_or_exe)?;
    ensure_not_uwp(&folder)?;

    let arch = detect_exe_arch(&exe_path)?;
    let sources: Vec<(String, PathBuf)> = ALL_PROXY_DLL_NAMES
        .iter()
        .filter_map(|&dll| find_proxy_dll(arch, dll).map(|src| (dll.to_string(), src)))
        .collect();
    if sources.is_empty() {
        return Err(format!(
            "No {} proxy DLLs built/available for '{}'.",
            arch.as_str(),
            exe_path.display()
        ));
    }

    let date = today_iso_date();
    let req = ProxyInstallRequest {
        folder: &folder,
        exe_path: &exe_path,
        arch,
        active_profile,
        games_list_path,
        installed_date: &date,
    };
    install_multiple_proxy_sources(&req, &sources)
}

pub fn install_to_game_folder(
    folder: &Path,
    dll_name: &str,
    active_profile: &MappingProfile,
    games_list_path: &Path,
) -> Result<GameEntry, String> {
    if dll_name == DEFAULT_PROXY_DLL_NAME {
        return install_to_game_target(folder, active_profile, games_list_path);
    }
    ensure_not_uwp(folder)?;

    let exe_path = find_primary_exe(folder)?;
    let arch = detect_exe_arch(&exe_path)?;
    let proxy_src = find_proxy_dll(arch, dll_name).ok_or_else(|| {
        format!(
            "No {} proxy DLL ({dll_name}) built/available for '{}'.",
            arch.as_str(),
            exe_path.display()
        )
    })?;

    let date = today_iso_date();
    let req = ProxyInstallRequest {
        folder,
        exe_path: &exe_path,
        arch,
        active_profile,
        games_list_path,
        installed_date: &date,
    };
    install_with_proxy_source(&req, &proxy_src, dll_name)
}

pub fn install_with_proxy_source(
    req: &ProxyInstallRequest<'_>,
    proxy_src: &Path,
    dll_name: &str,
) -> Result<GameEntry, String> {
    let sources = vec![(dll_name.to_string(), proxy_src.to_path_buf())];
    install_multiple_proxy_sources(req, &sources)
}

pub fn sync_profile_to_installed_games(profile: &MappingProfile, games_list_path: &Path) -> usize {
    let Ok(games) = load_games_list(games_list_path) else {
        return 0;
    };
    let mut synced = 0usize;
    for g in games {
        let cfg_dest = PathBuf::from(&g.folder_path).join("padbridge.padbridge");
        if save_profile_file(&cfg_dest, profile).is_ok() {
            synced += 1;
        }
    }
    synced
}

pub fn uninstall_from_game_folder(
    entry: &GameEntry,
    games_list_path: &Path,
) -> Result<usize, String> {
    let folder = PathBuf::from(&entry.folder_path);
    let mut removed = 0usize;
    for rel in &entry.installed_files {
        let target = folder.join(rel);
        if target.is_file() {
            fs::remove_file(&target)
                .map_err(|e| format!("Failed to remove '{}': {e}", target.display()))?;
            removed += 1;
        }
    }

    let mut games = load_games_list(games_list_path).unwrap_or_default();
    games.retain(|g| !g.folder_path.eq_ignore_ascii_case(&entry.folder_path));
    save_games_list(games_list_path, &games)?;
    Ok(removed)
}

fn resolve_folder_and_exe(folder_or_exe: &Path) -> Result<(PathBuf, PathBuf), String> {
    if folder_or_exe.is_file() {
        let dir = folder_or_exe
            .parent()
            .ok_or_else(|| format!("Invalid executable path '{}'.", folder_or_exe.display()))?
            .to_path_buf();
        Ok((dir, folder_or_exe.to_path_buf()))
    } else {
        let exe = find_primary_exe(folder_or_exe)?;
        Ok((folder_or_exe.to_path_buf(), exe))
    }
}

fn ensure_not_uwp(folder: &Path) -> Result<(), String> {
    if is_uwp_game_folder(folder) {
        return Err(
            "UWP / Game Pass / Microsoft Store games are NOT supported (encrypted/protected folder)."
                .to_string(),
        );
    }
    Ok(())
}

fn install_multiple_proxy_sources(
    req: &ProxyInstallRequest<'_>,
    sources: &[(String, PathBuf)],
) -> Result<GameEntry, String> {
    if is_uwp_game_folder(req.folder) {
        return Err("UWP / Game Pass / Microsoft Store games are NOT supported.".to_string());
    }
    let detected = detect_exe_arch(req.exe_path)?;
    if detected != req.arch {
        return Err(format!(
            "Architecture mismatch: '{}' is {}, cannot install {} DLL.",
            req.exe_path.display(),
            detected.as_str(),
            req.arch.as_str()
        ));
    }

    let copied_dlls = copy_proxy_dlls(req.folder, sources)?;
    let cfg_name = "padbridge.padbridge";
    write_standalone_profile(req.folder, cfg_name, req.active_profile, &copied_dlls)?;
    let entry = build_game_entry(req, copied_dlls, cfg_name);
    record_installed_game(req.games_list_path, &entry)?;
    Ok(entry)
}

fn copy_proxy_dlls(folder: &Path, sources: &[(String, PathBuf)]) -> Result<Vec<String>, String> {
    let mut copied = Vec::new();
    for (dll_name, proxy_src) in sources {
        let dll_dest = folder.join(dll_name);
        if let Err(e) = fs::copy(proxy_src, &dll_dest) {
            rollback_files(folder, &copied);
            return Err(format!(
                "Failed to copy proxy DLL to '{}': {e}",
                dll_dest.display()
            ));
        }
        copied.push(dll_name.clone());
    }
    Ok(copied)
}

fn write_standalone_profile(
    folder: &Path,
    cfg_name: &str,
    profile: &MappingProfile,
    copied_dlls: &[String],
) -> Result<(), String> {
    let cfg_dest = folder.join(cfg_name);
    if let Err(err) = save_profile_file(&cfg_dest, profile) {
        rollback_files(folder, copied_dlls);
        return Err(format!(
            "Failed to write standalone profile '{}': {err}",
            cfg_dest.display()
        ));
    }
    Ok(())
}

fn rollback_files(folder: &Path, rel_paths: &[String]) {
    for rel in rel_paths {
        let _ = fs::remove_file(folder.join(rel));
    }
}

fn build_game_entry(
    req: &ProxyInstallRequest<'_>,
    mut copied_dlls: Vec<String>,
    cfg_name: &str,
) -> GameEntry {
    let game_name = req
        .folder
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Game")
        .to_string();
    let primary_label = if copied_dlls.len() > 1 {
        "xinput1_4+1_3+9_1_0".to_string()
    } else {
        copied_dlls
            .first()
            .cloned()
            .unwrap_or_else(|| DEFAULT_PROXY_DLL_NAME.to_string())
    };
    copied_dlls.push(cfg_name.to_string());

    GameEntry {
        name: game_name,
        folder_path: req.folder.display().to_string(),
        exe_path: Some(req.exe_path.display().to_string()),
        arch: req.arch.as_str().to_string(),
        dll_name: primary_label,
        installed_date: req.installed_date.to_string(),
        installed_files: copied_dlls,
        has_anticheat: Some(has_anticheat_markers(req.folder)),
    }
}

fn record_installed_game(games_list_path: &Path, entry: &GameEntry) -> Result<(), String> {
    let mut games = load_games_list(games_list_path).unwrap_or_default();
    games.retain(|g| !g.folder_path.eq_ignore_ascii_case(&entry.folder_path));
    games.push(entry.clone());
    save_games_list(games_list_path, &games)
}
