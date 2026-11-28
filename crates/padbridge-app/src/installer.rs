use std::fs;
use std::path::{Path, PathBuf};

use padbridge_core::config::save_profile_file;
use padbridge_core::game::GameEntry;
use padbridge_core::games_store::{load_games_list, save_games_list};
use padbridge_core::mapping::MappingProfile;
use padbridge_core::pe::{PeArch, detect_exe_arch, is_uwp_game_folder};
use padbridge_ffi::today_iso_date;

pub const DEFAULT_PROXY_DLL_NAME: &str = "xinput1_3.dll";

pub fn default_games_list_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        return dir.join("games.list");
    }
    PathBuf::from("games.list")
}

pub fn find_primary_exe(folder: &Path) -> Result<PathBuf, String> {
    if !folder.is_dir() {
        return Err(format!(
            "Game folder '{}' does not exist.",
            folder.display()
        ));
    }

    let entries =
        fs::read_dir(folder).map_err(|e| format!("Failed to read '{}': {e}", folder.display()))?;

    let mut exes: Vec<(u64, bool, PathBuf)> = Vec::new();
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
            || name_lower.contains("dxsetup");
        let size = fs::metadata(&p).map_or(0, |m| m.len());
        exes.push((size, !deprioritize, p));
    }

    exes.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.0.cmp(&a.0)));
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
        if arch == PeArch::X64 {
            candidates.push(dir.join("padbridge_proxy.dll"));
        }
    }

    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("proxy").join(arch_dir).join(dll_name));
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

    candidates.into_iter().find(|p| p.is_file())
}

pub fn install_to_game_folder(
    folder: &Path,
    dll_name: &str,
    active_profile: &MappingProfile,
    games_list_path: &Path,
) -> Result<GameEntry, String> {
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

    let dll_dest = folder.join(dll_name);
    fs::copy(proxy_src, &dll_dest)
        .map_err(|e| format!("Failed to copy proxy DLL to '{}': {e}", dll_dest.display()))?;

    let cfg_name = "padbridge.padbridge";
    let cfg_dest = folder.join(cfg_name);
    if let Err(err) = save_profile_file(&cfg_dest, active_profile) {
        let _ = fs::remove_file(&dll_dest);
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

    let entry = GameEntry {
        name: game_name,
        folder_path: folder.display().to_string(),
        arch: arch.as_str().to_string(),
        dll_name: dll_name.to_string(),
        installed_date: installed_date.to_string(),
        installed_files: vec![dll_name.to_string(), cfg_name.to_string()],
    };

    let mut games = load_games_list(games_list_path).unwrap_or_default();
    games.retain(|g| !g.folder_path.eq_ignore_ascii_case(&entry.folder_path));
    games.push(entry.clone());
    save_games_list(games_list_path, &games)?;

    Ok(entry)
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
}
