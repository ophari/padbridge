use std::env;
use std::path::PathBuf;

const DEFAULT_VARIANT: &str = "xinput1_3";

fn main() {
    println!("cargo:rerun-if-env-changed=PADBRIDGE_PROXY_VARIANT");
    println!("cargo:rerun-if-changed=defs/xinput1_3.def");
    println!("cargo:rerun-if-changed=defs/xinput1_4.def");
    println!("cargo:rerun-if-changed=defs/xinput9_1_0.def");

    let target = env::var("TARGET").unwrap_or_default();
    let is_msvc = target.contains("windows-msvc");
    let is_gnu = target.contains("windows-gnu");
    if !is_msvc && !is_gnu {
        println!(
            "cargo:warning=padbridge-proxy ordinal .def exports are only linked on Windows targets (got '{target}')"
        );
        return;
    }

    let variant =
        env::var("PADBRIDGE_PROXY_VARIANT").unwrap_or_else(|_| DEFAULT_VARIANT.to_string());
    let def_file = match variant.as_str() {
        "xinput1_3" | "xinput1_4" | "xinput9_1_0" => format!("{variant}.def"),
        other => {
            println!(
                "cargo:warning=Unsupported PADBRIDGE_PROXY_VARIANT '{other}'; falling back to '{DEFAULT_VARIANT}'"
            );
            format!("{DEFAULT_VARIANT}.def")
        }
    };

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let def_path = manifest_dir.join("defs").join(def_file);
    if is_msvc {
        println!("cargo:rustc-cdylib-link-arg=/DEF:{}", def_path.display());
    } else {
        // MinGW `ld` accepts module-definition (.def) files directly as linker inputs.
        println!("cargo:rustc-cdylib-link-arg={}", def_path.display());
    }
}
