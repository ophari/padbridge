use std::fs;
use std::path::{Path, PathBuf};

use padbridge_core::pe::PeArch;

use crate::installer::DEFAULT_PROXY_DLL_NAME;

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
    let mut exes: Vec<(bool, u64, PathBuf)> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_exe_file(p))
        .map(|p| {
            let size = fs::metadata(&p).map_or(0, |m| m.len());
            (!is_deprioritized_exe(&p), size, p)
        })
        .collect();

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
        push_exe_relative_candidates(dir, arch, arch_dir, dll_name, &mut candidates);
    }
    if let Ok(cwd) = std::env::current_dir() {
        push_cwd_candidates(&cwd, arch, arch_dir, dll_name, &mut candidates);
    }

    candidates.into_iter().find(|p| p.is_file())
}

fn is_exe_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
}

fn is_deprioritized_exe(path: &Path) -> bool {
    let name_lower = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    name_lower.starts_with("unins")
        || name_lower.contains("crash")
        || name_lower.contains("redist")
        || name_lower.contains("dxsetup")
        || name_lower.contains("trial")
        || name_lower.contains("launcher")
        || name_lower.contains("setup")
        || name_lower.contains("anticheat")
}

pub(crate) fn release_dist_dir_name() -> String {
    format!("padbridge-v{}", env!("CARGO_PKG_VERSION"))
}

fn push_exe_relative_candidates(
    dir: &Path,
    arch: PeArch,
    arch_dir: &str,
    dll_name: &str,
    out: &mut Vec<PathBuf>,
) {
    let dist_dir = release_dist_dir_name();
    out.push(dir.join("proxy").join(arch_dir).join(dll_name));
    if let Some(repo_root) = dir.parent().and_then(Path::parent) {
        out.push(
            repo_root
                .join("dist")
                .join(&dist_dir)
                .join("proxy")
                .join(arch_dir)
                .join(dll_name),
        );
    }
    if arch == PeArch::X64 && dll_name.eq_ignore_ascii_case(DEFAULT_PROXY_DLL_NAME) {
        out.push(dir.join("padbridge_proxy.dll"));
    }
}

fn push_cwd_candidates(
    cwd: &Path,
    arch: PeArch,
    arch_dir: &str,
    dll_name: &str,
    out: &mut Vec<PathBuf>,
) {
    let dist_dir = release_dist_dir_name();
    out.push(cwd.join("proxy").join(arch_dir).join(dll_name));
    out.push(
        cwd.join("dist")
            .join(&dist_dir)
            .join("proxy")
            .join(arch_dir)
            .join(dll_name),
    );
    if !dll_name.eq_ignore_ascii_case(DEFAULT_PROXY_DLL_NAME) {
        return;
    }
    match arch {
        PeArch::X64 => {
            out.push(
                cwd.join("target")
                    .join("release")
                    .join("padbridge_proxy.dll"),
            );
            out.push(cwd.join("target").join("debug").join("padbridge_proxy.dll"));
        }
        PeArch::X86 => {
            let target = cwd.join("target").join("i686-pc-windows-msvc");
            out.push(target.join("release").join("padbridge_proxy.dll"));
            out.push(target.join("debug").join("padbridge_proxy.dll"));
        }
    }
}
