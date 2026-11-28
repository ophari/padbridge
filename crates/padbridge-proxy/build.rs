use std::env;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=PADBRIDGE_PROXY_VARIANT");
    println!("cargo:rerun-if-changed=defs/xinput1_3.def");
    println!("cargo:rerun-if-changed=defs/xinput1_4.def");
    println!("cargo:rerun-if-changed=defs/xinput9_1_0.def");

    let target = env::var("TARGET").unwrap_or_default();
    if !target.contains("windows-msvc") {
        return;
    }

    let variant = env::var("PADBRIDGE_PROXY_VARIANT").unwrap_or_else(|_| "xinput1_3".to_string());
    let def_file = match variant.as_str() {
        "xinput1_3" | "xinput1_4" | "xinput9_1_0" => format!("{variant}.def"),
        other => panic!("Unsupported PADBRIDGE_PROXY_VARIANT '{other}'"),
    };

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let def_path = manifest_dir.join("defs").join(def_file);
    println!("cargo:rustc-cdylib-link-arg=/DEF:{}", def_path.display());
}
