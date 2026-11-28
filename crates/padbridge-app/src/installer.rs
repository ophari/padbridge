use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

use padbridge_core::config::save_profile_file;
use padbridge_core::game::GameEntry;
use padbridge_core::games_store::{load_games_list, save_games_list};
use padbridge_core::mapping::MappingProfile;
use padbridge_core::pe::{PeArch, detect_exe_arch, is_uwp_game_folder};
use padbridge_ffi::today_iso_date;

pub const DEFAULT_PROXY_DLL_NAME: &str = "xinput1_3.dll";
pub const ALL_PROXY_DLL_NAMES: [&str; 3] = ["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveredGame {
    pub name: String,
    pub folder_path: PathBuf,
    pub exe_path: PathBuf,
    pub arch: PeArch,
    pub has_anticheat: bool,
}

pub fn default_games_list_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        return dir.join("games.list");
    }
    PathBuf::from("games.list")
}

pub fn find_primary_exe(folder: &Path) -> Result<PathBuf, String> {
    if folder.is_file() {
        return Ok(folder.to_path_buf());
    }
    if !folder.is_dir() {
        return Err(format!(
            "Game folder '{}' does not exist.",
            folder.display()
        ));
    }

    let entries =
        fs::read_dir(folder).map_err(|e| format!("Failed to read '{}': {e}", folder.display()))?;

    let mut exes: Vec<(bool, u64, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let is_exe = p
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
        if !is_exe {
            continue;
        }
        let name_lower = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let deprioritize = name_lower.starts_with("unins")
            || name_lower.contains("crash")
            || name_lower.contains("redist")
            || name_lower.contains("dxsetup")
            || name_lower.contains("trial")
            || name_lower.contains("launcher")
            || name_lower.contains("setup")
            || name_lower.contains("anticheat");
        let size = fs::metadata(&p).map_or(0, |m| m.len());
        exes.push((!deprioritize, size, p));
    }

    exes.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    exes.into_iter()
        .next()
        .map(|(_, _, p)| p)
        .ok_or_else(|| format!("No .exe file found inside '{}'.", folder.display()))
}

pub fn find_proxy_dll(arch: PeArch, dll_name: &str) -> Option<PathBuf> {
    let arch_dir = arch.as_str();
    let mut candidates = Vec::new();

    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("proxy").join(arch_dir).join(dll_name));
        // Support running directly from target/release when dist/padbridge-v1.0-rc1 is built
        if let Some(repo_root) = dir.parent().and_then(Path::parent) {
            candidates.push(
                repo_root
                    .join("dist")
                    .join("padbridge-v1.0-rc1")
                    .join("proxy")
                    .join(arch_dir)
                    .join(dll_name),
            );
        }
        if arch == PeArch::X64 && dll_name.eq_ignore_ascii_case(DEFAULT_PROXY_DLL_NAME) {
            candidates.push(dir.join("padbridge_proxy.dll"));
        }
    }

    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("proxy").join(arch_dir).join(dll_name));
        candidates.push(
            cwd.join("dist")
                .join("padbridge-v1.0-rc1")
                .join("proxy")
                .join(arch_dir)
                .join(dll_name),
        );
        if dll_name.eq_ignore_ascii_case(DEFAULT_PROXY_DLL_NAME) {
            match arch {
                PeArch::X64 => {
                    candidates.push(
                        cwd.join("target")
                            .join("release")
                            .join("padbridge_proxy.dll"),
                    );
                    candidates.push(cwd.join("target").join("debug").join("padbridge_proxy.dll"));
                }
                PeArch::X86 => {
                    candidates.push(
                        cwd.join("target")
                            .join("i686-pc-windows-msvc")
                            .join("release")
                            .join("padbridge_proxy.dll"),
                    );
                    candidates.push(
                        cwd.join("target")
                            .join("i686-pc-windows-msvc")
                            .join("debug")
                            .join("padbridge_proxy.dll"),
                    );
                }
            }
        }
    }

    candidates.into_iter().find(|p| p.is_file())
}

pub fn install_to_game_target(
    folder_or_exe: &Path,
    active_profile: &MappingProfile,
    games_list_path: &Path,
) -> Result<GameEntry, String> {
    let (folder, exe_path) = if folder_or_exe.is_file() {
        let dir = folder_or_exe
            .parent()
            .ok_or_else(|| format!("Invalid executable path '{}'.", folder_or_exe.display()))?
            .to_path_buf();
        (dir, folder_or_exe.to_path_buf())
    } else {
        let exe = find_primary_exe(folder_or_exe)?;
        (folder_or_exe.to_path_buf(), exe)
    };

    if is_uwp_game_folder(&folder) {
        return Err(
            "UWP / Game Pass / Microsoft Store games are NOT supported (encrypted/protected folder)."
                .to_string(),
        );
    }

    let arch = detect_exe_arch(&exe_path)?;
    let mut sources: Vec<(String, PathBuf)> = Vec::new();
    for dll_name in ALL_PROXY_DLL_NAMES {
        if let Some(src) = find_proxy_dll(arch, dll_name) {
            sources.push((dll_name.to_string(), src));
        }
    }
    if sources.is_empty() {
        return Err(format!(
            "No {} proxy DLLs built/available for '{}'.",
            arch.as_str(),
            exe_path.display()
        ));
    }

    let date = today_iso_date();
    install_multiple_proxy_sources(
        &folder,
        &exe_path,
        arch,
        &sources,
        active_profile,
        games_list_path,
        &date,
    )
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
    if is_uwp_game_folder(folder) {
        return Err(
            "UWP / Game Pass / Microsoft Store games are NOT supported (encrypted/protected folder)."
                .to_string(),
        );
    }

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
    install_with_proxy_source(
        folder,
        &exe_path,
        arch,
        &proxy_src,
        dll_name,
        active_profile,
        games_list_path,
        &date,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn install_with_proxy_source(
    folder: &Path,
    exe_path: &Path,
    arch: PeArch,
    proxy_src: &Path,
    dll_name: &str,
    active_profile: &MappingProfile,
    games_list_path: &Path,
    installed_date: &str,
) -> Result<GameEntry, String> {
    let sources = vec![(dll_name.to_string(), proxy_src.to_path_buf())];
    install_multiple_proxy_sources(
        folder,
        exe_path,
        arch,
        &sources,
        active_profile,
        games_list_path,
        installed_date,
    )
}

fn install_multiple_proxy_sources(
    folder: &Path,
    exe_path: &Path,
    arch: PeArch,
    sources: &[(String, PathBuf)],
    active_profile: &MappingProfile,
    games_list_path: &Path,
    installed_date: &str,
) -> Result<GameEntry, String> {
    if is_uwp_game_folder(folder) {
        return Err("UWP / Game Pass / Microsoft Store games are NOT supported.".to_string());
    }
    let detected = detect_exe_arch(exe_path)?;
    if detected != arch {
        return Err(format!(
            "Architecture mismatch: '{}' is {}, cannot install {} DLL.",
            exe_path.display(),
            detected.as_str(),
            arch.as_str()
        ));
    }

    let mut copied_dlls: Vec<String> = Vec::new();
    for (dll_name, proxy_src) in sources {
        let dll_dest = folder.join(dll_name);
        if let Err(e) = fs::copy(proxy_src, &dll_dest) {
            for prev in &copied_dlls {
                let _ = fs::remove_file(folder.join(prev));
            }
            return Err(format!(
                "Failed to copy proxy DLL to '{}': {e}",
                dll_dest.display()
            ));
        }
        copied_dlls.push(dll_name.clone());
    }

    let cfg_name = "padbridge.padbridge";
    let cfg_dest = folder.join(cfg_name);
    if let Err(err) = save_profile_file(&cfg_dest, active_profile) {
        for prev in &copied_dlls {
            let _ = fs::remove_file(folder.join(prev));
        }
        return Err(format!(
            "Failed to write standalone profile '{}': {err}",
            cfg_dest.display()
        ));
    }

    let game_name = folder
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

    let mut installed_files = copied_dlls;
    installed_files.push(cfg_name.to_string());

    let entry = GameEntry {
        name: game_name,
        folder_path: folder.display().to_string(),
        arch: arch.as_str().to_string(),
        dll_name: primary_label,
        installed_date: installed_date.to_string(),
        installed_files,
    };

    let mut games = load_games_list(games_list_path).unwrap_or_default();
    games.retain(|g| !g.folder_path.eq_ignore_ascii_case(&entry.folder_path));
    games.push(entry.clone());
    save_games_list(games_list_path, &games)?;

    Ok(entry)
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

const MAX_ANTICHEAT_SCAN_DEPTH: usize = 6;

const ANTICHEAT_MARKERS: &[&str] = &[
    "easyanticheat",
    "battleye",
    "eaanticheat",
    "vanguard",
    "xigncode",
    "gameguard",
];

fn is_anticheat_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    ANTICHEAT_MARKERS
        .iter()
        .any(|marker| lower.contains(marker))
}

pub fn has_anticheat_markers(folder: &Path) -> bool {
    let mut queue = VecDeque::new();
    queue.push_back((folder.to_path_buf(), 0_usize));
    while let Some((dir, depth)) = queue.pop_front() {
        if scan_dir_for_anticheat(&dir, depth, &mut queue) {
            return true;
        }
    }
    false
}

fn scan_dir_for_anticheat(
    dir: &Path,
    depth: usize,
    queue: &mut VecDeque<(PathBuf, usize)>,
) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_anticheat_name(&name) {
            return true;
        }
        if depth < MAX_ANTICHEAT_SCAN_DEPTH
            && let Ok(ft) = entry.file_type()
            && ft.is_dir()
        {
            queue.push_back((entry.path(), depth + 1));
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
    if full_lower.contains("\\windows\\")
        || full_lower.contains("\\windowsapps\\")
        || full_lower.contains("\\appdata\\local\\programs\\")
        || full_lower.contains("\\microsoft\\")
        || full_lower.contains("\\google\\chrome\\")
    {
        return false;
    }

    let exe_name = exe_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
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
    if IGNORED_EXES.contains(&exe_name.as_str())
        || exe_name.starts_with("unins")
        || exe_name.contains("setup")
        || exe_name.contains("installer")
        || exe_name.contains("crash")
    {
        return false;
    }

    if detect_exe_arch(exe_path).is_err() {
        return false;
    }

    // Known game library roots
    if full_lower.contains("\\steamapps\\common\\")
        || full_lower.contains("\\epic games\\")
        || full_lower.contains("\\gog games\\")
        || full_lower.contains("\\ea games\\")
        || full_lower.contains("\\ubisoft game launcher\\games\\")
        || full_lower.contains("\\games\\")
    {
        return true;
    }

    // Heuristic check for sibling game engine / graphics / Steam / EOS files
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
            || n == "d3dcompiler_47.dll"
        {
            return true;
        }
    }

    false
}

fn extract_vdf_kv(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim();
    if !trimmed.starts_with('"') {
        return None;
    }
    let rest = &trimmed[1..];
    let key_end = rest.find('"')?;
    let key = &rest[..key_end];
    let after_key = rest[key_end + 1..].trim();
    if !after_key.starts_with('"') {
        return None;
    }
    let val_rest = &after_key[1..];
    let val_end = val_rest.find('"')?;
    let val = &val_rest[..val_end];
    Some((key, val))
}

fn find_steam_library_dirs() -> Vec<PathBuf> {
    let mut roots = BTreeSet::new();
    let candidates = [
        r"C:\Program Files (x86)\Steam",
        r"C:\Program Files\Steam",
        r"C:\Steam",
        r"D:\Steam",
        r"D:\SteamLibrary",
        r"E:\Steam",
        r"E:\SteamLibrary",
        r"F:\SteamLibrary",
    ];
    for c in candidates {
        let p = PathBuf::from(c);
        if p.join("steamapps").is_dir() {
            roots.insert(p);
        }
    }

    let initial: Vec<PathBuf> = roots.iter().cloned().collect();
    for root in initial {
        let vdf_path = root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(text) = fs::read_to_string(vdf_path) {
            for line in text.lines() {
                if let Some((k, v)) = extract_vdf_kv(line)
                    && k.eq_ignore_ascii_case("path")
                {
                    let unescaped = v.replace("\\\\", "\\");
                    let lib_path = PathBuf::from(unescaped);
                    if lib_path.join("steamapps").is_dir() {
                        roots.insert(lib_path);
                    }
                }
            }
        }
    }

    roots.into_iter().collect()
}

pub fn discover_installed_games() -> Vec<DiscoveredGame> {
    let mut discovered: Vec<DiscoveredGame> = Vec::new();
    let mut seen_folders = BTreeSet::new();

    for steam_root in find_steam_library_dirs() {
        let steamapps = steam_root.join("steamapps");
        let Ok(entries) = fs::read_dir(&steamapps) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let fname = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !(fname.starts_with("appmanifest_") && fname.ends_with(".acf")) {
                continue;
            }
            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            let mut appid = String::new();
            let mut name = String::new();
            let mut installdir = String::new();
            for line in content.lines() {
                if let Some((k, v)) = extract_vdf_kv(line) {
                    if k.eq_ignore_ascii_case("appid") {
                        appid = v.to_string();
                    } else if k.eq_ignore_ascii_case("name") {
                        name = v.to_string();
                    } else if k.eq_ignore_ascii_case("installdir") {
                        installdir = v.replace("\\\\", "\\");
                    }
                }
            }
            if appid == "228980"
                || installdir.is_empty()
                || name.to_ascii_lowercase().contains("redistributable")
                || name.to_ascii_lowercase().contains("proton")
            {
                continue;
            }
            let folder = steamapps.join("common").join(&installdir);
            let key = folder.to_string_lossy().to_ascii_lowercase();
            if seen_folders.contains(&key) || !folder.is_dir() || is_uwp_game_folder(&folder) {
                continue;
            }
            if let Ok(exe_path) = find_primary_exe(&folder)
                && let Ok(arch) = detect_exe_arch(&exe_path)
            {
                seen_folders.insert(key);
                let has_ac = has_anticheat_markers(&folder);
                discovered.push(DiscoveredGame {
                    name: if name.is_empty() { installdir } else { name },
                    folder_path: folder,
                    exe_path,
                    arch,
                    has_anticheat: has_ac,
                });
            }
        }
    }

    discovered.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
    });
    discovered
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_pe(machine: u16) -> Vec<u8> {
        let mut buf = vec![0_u8; 0x90];
        buf[0] = b'M';
        buf[1] = b'Z';
        buf[0x3C..0x40].copy_from_slice(&0x80_u32.to_le_bytes());
        buf[0x80..0x84].copy_from_slice(b"PE\0\0");
        buf[0x84..0x86].copy_from_slice(&machine.to_le_bytes());
        buf
    }

    #[test]
    fn install_and_uninstall_preserve_game_files() {
        let root = std::env::temp_dir().join(format!("padbridge_inst_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let game_dir = root.join("CoolGame");
        fs::create_dir_all(&game_dir).unwrap();

        let exe_path = game_dir.join("CoolGame.exe");
        fs::write(&exe_path, synthetic_pe(0x8664)).unwrap();
        let fake_proxy = root.join("fake_proxy.dll");
        fs::write(&fake_proxy, b"MZ-PROXY").unwrap();
        let games_list = root.join("games.list");

        let profile = MappingProfile::default_generic();
        let entry = install_with_proxy_source(
            &game_dir,
            &exe_path,
            PeArch::X64,
            &fake_proxy,
            DEFAULT_PROXY_DLL_NAME,
            &profile,
            &games_list,
            "2026-11-28",
        )
        .unwrap();

        assert_eq!(entry.arch, "x64");
        assert!(game_dir.join("xinput1_3.dll").is_file());
        assert!(game_dir.join("padbridge.padbridge").is_file());
        assert_eq!(load_games_list(&games_list).unwrap().len(), 1);

        let removed = uninstall_from_game_folder(&entry, &games_list).unwrap();
        assert_eq!(removed, 2);
        assert!(!game_dir.join("xinput1_3.dll").exists());
        assert!(!game_dir.join("padbridge.padbridge").exists());
        assert!(exe_path.is_file());
        assert!(load_games_list(&games_list).unwrap().is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_uwp_arch_mismatch_and_readonly_target() {
        let root = std::env::temp_dir().join(format!("padbridge_inst_err_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let uwp_dir = root.join("UwpGame");
        fs::create_dir_all(&uwp_dir).unwrap();
        fs::write(uwp_dir.join("AppxManifest.xml"), "<Package/>").unwrap();
        let profile = MappingProfile::default_generic();
        let games_list = root.join("games.list");
        assert!(
            install_to_game_folder(&uwp_dir, DEFAULT_PROXY_DLL_NAME, &profile, &games_list)
                .is_err()
        );

        let x86_dir = root.join("OldGame32");
        fs::create_dir_all(&x86_dir).unwrap();
        let exe32 = x86_dir.join("OldGame.exe");
        fs::write(&exe32, synthetic_pe(0x014C)).unwrap();
        let fake_proxy = root.join("fake_proxy.dll");
        fs::write(&fake_proxy, b"MZ-PROXY").unwrap();
        assert!(
            install_with_proxy_source(
                &x86_dir,
                &exe32,
                PeArch::X64,
                &fake_proxy,
                DEFAULT_PROXY_DLL_NAME,
                &profile,
                &games_list,
                "2026-11-28"
            )
            .is_err()
        );

        let ro_dir = root.join("ReadOnlyGame");
        fs::create_dir_all(&ro_dir).unwrap();
        let exe64 = ro_dir.join("Game64.exe");
        fs::write(&exe64, synthetic_pe(0x8664)).unwrap();
        let locked_dll = ro_dir.join("xinput1_3.dll");
        fs::write(&locked_dll, b"LOCKED").unwrap();
        let mut perms = fs::metadata(&locked_dll).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&locked_dll, perms).unwrap();

        let ro_res = install_with_proxy_source(
            &ro_dir,
            &exe64,
            PeArch::X64,
            &fake_proxy,
            DEFAULT_PROXY_DLL_NAME,
            &profile,
            &games_list,
            "2026-11-28",
        );
        assert!(ro_res.is_err());

        let mut perms2 = fs::metadata(&locked_dll).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perms2.set_readonly(false);
        let _ = fs::set_permissions(&locked_dll, perms2);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn detects_anticheat_markers_recursively_in_subfolders() {
        let root = std::env::temp_dir().join(format!("padbridge_ac_pos_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);

        let cases = [
            ("GameEacNested", "Binaries/Win64/EasyAntiCheat/launcher.cfg"),
            ("GameBattlEye", "Engine/ThirdParty/BEService_BattlEye.exe"),
            ("GameXigncode", "Bin/XignCode3/x3.xem"),
            ("GameGuardGame", "Client/nProtect/GameGuard.des"),
        ];

        for (game_name, rel_path) in cases {
            let game_dir = root.join(game_name);
            let marker = game_dir.join(rel_path);
            fs::create_dir_all(marker.parent().unwrap()).unwrap();
            fs::write(&marker, b"marker").unwrap();
            assert!(
                has_anticheat_markers(&game_dir),
                "expected anti-cheat detection for '{game_name}' ({rel_path})"
            );
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn allows_clean_game_folder_and_missing_folder() {
        let root = std::env::temp_dir().join(format!("padbridge_ac_neg_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);

        let clean_game = root.join("CleanSinglePlayer");
        let bin_dir = clean_game.join("Binaries").join("Win64");
        let data_dir = clean_game.join("Data").join("Levels");
        fs::create_dir_all(&bin_dir).unwrap();
        fs::create_dir_all(&data_dir).unwrap();
        fs::write(bin_dir.join("CleanGame.exe"), b"MZ").unwrap();
        fs::write(data_dir.join("level01.pak"), b"DATA").unwrap();

        assert!(!has_anticheat_markers(&clean_game));
        assert!(!has_anticheat_markers(&root.join("DoesNotExist")));

        let _ = fs::remove_dir_all(&root);
    }
}
