use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let workspace_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .unwrap_or(&manifest_dir);
    let ico_path = workspace_root.join("assets").join("padbridge.ico");
    let manifest_path = workspace_root.join("assets").join("padbridge.manifest");
    println!("cargo:rerun-if-changed={}", ico_path.display());
    println!("cargo:rerun-if-changed={}", manifest_path.display());

    let mut rc_content = String::new();
    if ico_path.is_file() {
        let ico_escaped = ico_path.to_string_lossy().replace('\\', "/");
        rc_content.push_str(&format!("101 ICON \"{ico_escaped}\"\r\n"));
    } else {
        println!(
            "cargo:warning=App icon not found at {}; skipping Windows icon resource.",
            ico_path.display()
        );
    }

    let has_manifest = manifest_path.is_file();
    if has_manifest {
        let manifest_escaped = manifest_path.to_string_lossy().replace('\\', "/");
        rc_content.push_str(&format!("1 24 \"{manifest_escaped}\"\r\n"));
    }

    if rc_content.is_empty() {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let rc_path = out_dir.join("padbridge.rc");
    let res_path = out_dir.join("padbridge.res");

    if let Err(err) = fs::write(&rc_path, rc_content) {
        println!("cargo:warning=Failed to write resource script: {err}");
        return;
    }

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let compiled = if target_env == "gnu" {
        compile_with_windres(&rc_path, &res_path)
    } else {
        compile_with_rc(&rc_path, &res_path)
    };

    if compiled && res_path.is_file() {
        if has_manifest && target_env != "gnu" {
            println!("cargo:rustc-link-arg-bin=padbridge=/MANIFEST:NO");
        }
        println!("cargo:rustc-link-arg-bin=padbridge={}", res_path.display());
    } else {
        println!(
            "cargo:warning=Windows resource compiler not available; building without embedded resources."
        );
    }
}

fn compile_with_rc(rc_path: &Path, res_path: &Path) -> bool {
    let rc_exe = find_rc_exe().unwrap_or_else(|| PathBuf::from("rc.exe"));
    Command::new(rc_exe)
        .arg("/nologo")
        .arg("/fo")
        .arg(res_path)
        .arg(rc_path)
        .status()
        .is_ok_and(|s| s.success())
}

fn compile_with_windres(rc_path: &Path, res_path: &Path) -> bool {
    Command::new("windres")
        .arg("-O")
        .arg("coff")
        .arg("-i")
        .arg(rc_path)
        .arg("-o")
        .arg(res_path)
        .status()
        .is_ok_and(|s| s.success())
}

fn find_rc_exe() -> Option<PathBuf> {
    if Command::new("rc.exe").arg("/?").output().is_ok() {
        return Some(PathBuf::from("rc.exe"));
    }
    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let entries = fs::read_dir(kits_bin).ok()?;
    let mut versions: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    versions.sort();
    versions.reverse();
    for ver in versions {
        let candidate = ver.join("x64").join("rc.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}
