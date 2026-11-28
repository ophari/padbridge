use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use padbridge_core::pe::{PeArch, detect_exe_arch, is_uwp_game_folder};

use crate::installer::auto_attach::has_anticheat_markers;
use crate::installer::locate::find_primary_exe;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveredGame {
    pub name: String,
    pub folder_path: PathBuf,
    pub exe_path: PathBuf,
    pub arch: PeArch,
    pub has_anticheat: bool,
}

struct AppManifest {
    appid: String,
    name: String,
    installdir: String,
}

pub fn discover_installed_games() -> Vec<DiscoveredGame> {
    let mut discovered = Vec::new();
    let mut seen_folders = BTreeSet::new();

    for steam_root in find_steam_library_dirs() {
        scan_steamapps_dir(
            &steam_root.join("steamapps"),
            &mut seen_folders,
            &mut discovered,
        );
    }

    discovered.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
    });
    discovered
}

fn scan_steamapps_dir(
    steamapps: &Path,
    seen_folders: &mut BTreeSet<String>,
    discovered: &mut Vec<DiscoveredGame>,
) {
    let Ok(entries) = fs::read_dir(steamapps) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !is_appmanifest_file(&path) {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let manifest = parse_appmanifest(&content);
        if should_skip_manifest(&manifest) {
            continue;
        }
        if let Some(game) = resolve_discovered_game(steamapps, manifest, seen_folders) {
            discovered.push(game);
        }
    }
}

fn is_appmanifest_file(path: &Path) -> bool {
    let fname = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    fname.starts_with("appmanifest_") && fname.ends_with(".acf")
}

fn parse_appmanifest(content: &str) -> AppManifest {
    let mut manifest = AppManifest {
        appid: String::new(),
        name: String::new(),
        installdir: String::new(),
    };
    for line in content.lines() {
        if let Some((k, v)) = extract_vdf_kv(line) {
            if k.eq_ignore_ascii_case("appid") {
                manifest.appid = v.to_string();
            } else if k.eq_ignore_ascii_case("name") {
                manifest.name = v.to_string();
            } else if k.eq_ignore_ascii_case("installdir") {
                manifest.installdir = v.replace("\\\\", "\\");
            }
        }
    }
    manifest
}

// Steamworks Common Redistributables is a shared runtime package, not a playable game.
const STEAMWORKS_COMMON_REDIST_APPID: &str = "228980";

fn should_skip_manifest(m: &AppManifest) -> bool {
    let lower_name = m.name.to_ascii_lowercase();
    m.appid == STEAMWORKS_COMMON_REDIST_APPID
        || m.installdir.is_empty()
        || lower_name.contains("redistributable")
        || lower_name.contains("proton")
}

fn resolve_discovered_game(
    steamapps: &Path,
    manifest: AppManifest,
    seen_folders: &mut BTreeSet<String>,
) -> Option<DiscoveredGame> {
    let folder = steamapps.join("common").join(&manifest.installdir);
    let key = folder.to_string_lossy().to_ascii_lowercase();
    if seen_folders.contains(&key) || !folder.is_dir() || is_uwp_game_folder(&folder) {
        return None;
    }
    let exe_path = find_primary_exe(&folder).ok()?;
    let arch = detect_exe_arch(&exe_path).ok()?;
    seen_folders.insert(key);
    let has_anticheat = has_anticheat_markers(&folder);
    Some(DiscoveredGame {
        name: if manifest.name.is_empty() {
            manifest.installdir
        } else {
            manifest.name
        },
        folder_path: folder,
        exe_path,
        arch,
        has_anticheat,
    })
}

fn extract_vdf_kv(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix('"')?;
    let key_end = rest.find('"')?;
    let key = &rest[..key_end];
    let after_key = rest[key_end + 1..].trim();
    let val_rest = after_key.strip_prefix('"')?;
    let val_end = val_rest.find('"')?;
    Some((key, &val_rest[..val_end]))
}

fn steam_install_roots() -> Vec<PathBuf> {
    let mut roots = BTreeSet::new();
    for var in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Ok(base) = std::env::var(var) {
            let candidate = PathBuf::from(base).join("Steam");
            if candidate.join("steamapps").is_dir() {
                roots.insert(candidate);
            }
        }
    }
    for fallback in [r"C:\Program Files (x86)\Steam", r"C:\Program Files\Steam"] {
        let candidate = PathBuf::from(fallback);
        if candidate.join("steamapps").is_dir() {
            roots.insert(candidate);
        }
    }
    roots.into_iter().collect()
}

fn find_steam_library_dirs() -> Vec<PathBuf> {
    let mut roots = BTreeSet::new();
    for root in steam_install_roots() {
        roots.insert(root.clone());
        collect_vdf_libraries(
            &root.join("steamapps").join("libraryfolders.vdf"),
            &mut roots,
        );
    }
    roots.into_iter().collect()
}

fn collect_vdf_libraries(vdf_path: &Path, roots: &mut BTreeSet<PathBuf>) {
    let Ok(text) = fs::read_to_string(vdf_path) else {
        return;
    };
    for line in text.lines() {
        if let Some((k, v)) = extract_vdf_kv(line)
            && k.eq_ignore_ascii_case("path")
        {
            let lib_path = PathBuf::from(v.replace("\\\\", "\\"));
            if lib_path.join("steamapps").is_dir() {
                roots.insert(lib_path);
            }
        }
    }
}
