use std::fs;

use padbridge_core::games_store::load_games_list;
use padbridge_core::mapping::MappingProfile;
use padbridge_core::pe::PeArch;

use crate::installer::{
    DEFAULT_PROXY_DLL_NAME, ProxyInstallRequest, has_anticheat_markers, install_to_game_folder,
    install_with_proxy_source, uninstall_from_game_folder,
};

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
    let req = ProxyInstallRequest {
        folder: &game_dir,
        exe_path: &exe_path,
        arch: PeArch::X64,
        active_profile: &profile,
        games_list_path: &games_list,
        installed_date: "2026-11-28",
    };
    let entry = install_with_proxy_source(&req, &fake_proxy, DEFAULT_PROXY_DLL_NAME).unwrap();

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
        install_to_game_folder(&uwp_dir, DEFAULT_PROXY_DLL_NAME, &profile, &games_list).is_err()
    );

    let x86_dir = root.join("OldGame32");
    fs::create_dir_all(&x86_dir).unwrap();
    let exe32 = x86_dir.join("OldGame.exe");
    fs::write(&exe32, synthetic_pe(0x014C)).unwrap();
    let fake_proxy = root.join("fake_proxy.dll");
    fs::write(&fake_proxy, b"MZ-PROXY").unwrap();
    let mismatch_req = ProxyInstallRequest {
        folder: &x86_dir,
        exe_path: &exe32,
        arch: PeArch::X64,
        active_profile: &profile,
        games_list_path: &games_list,
        installed_date: "2026-11-28",
    };
    assert!(install_with_proxy_source(&mismatch_req, &fake_proxy, DEFAULT_PROXY_DLL_NAME).is_err());

    let ro_dir = root.join("ReadOnlyGame");
    fs::create_dir_all(&ro_dir).unwrap();
    let exe64 = ro_dir.join("Game64.exe");
    fs::write(&exe64, synthetic_pe(0x8664)).unwrap();
    let locked_dll = ro_dir.join("xinput1_3.dll");
    fs::write(&locked_dll, b"LOCKED").unwrap();
    let mut perms = fs::metadata(&locked_dll).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&locked_dll, perms).unwrap();

    let ro_req = ProxyInstallRequest {
        folder: &ro_dir,
        exe_path: &exe64,
        arch: PeArch::X64,
        active_profile: &profile,
        games_list_path: &games_list,
        installed_date: "2026-11-28",
    };
    let ro_res = install_with_proxy_source(&ro_req, &fake_proxy, DEFAULT_PROXY_DLL_NAME);
    assert!(ro_res.is_err());

    let mut perms2 = fs::metadata(&locked_dll).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perms2.set_readonly(false);
    let _ = fs::set_permissions(&locked_dll, perms2);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn detects_anticheat_markers_recursively_including_xigncode_and_gameguard() {
    let root = std::env::temp_dir().join(format!("padbridge_ac_rec_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);

    let eac_game = root.join("EacSubfolderGame");
    fs::create_dir_all(eac_game.join("EasyAntiCheat")).unwrap();
    fs::write(
        eac_game.join("EasyAntiCheat").join("EasyAntiCheat_EOS.exe"),
        b"eac",
    )
    .unwrap();
    assert!(has_anticheat_markers(&eac_game));

    let xign_game = root.join("XignGame");
    fs::create_dir_all(xign_game.join("Bin").join("XignCode")).unwrap();
    assert!(has_anticheat_markers(&xign_game));

    let gg_game = root.join("GameGuardGame");
    fs::create_dir_all(gg_game.join("Data").join("GameGuard")).unwrap();
    assert!(has_anticheat_markers(&gg_game));

    let clean_game = root.join("CleanIndie");
    fs::create_dir_all(clean_game.join("Data").join("Assets")).unwrap();
    fs::write(
        clean_game.join("Data").join("Assets").join("level.pak"),
        b"ok",
    )
    .unwrap();
    assert!(!has_anticheat_markers(&clean_game));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn release_dist_dir_uses_cargo_pkg_version() {
    assert_eq!(
        crate::installer::locate::release_dist_dir_name(),
        format!("padbridge-v{}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn auto_attach_rejects_desktop_apps_with_d3dcompiler_and_appdata_paths() {
    let root = std::env::temp_dir().join(format!("padbridge_aa_reject_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);

    let appdata_dir = root.join("AppData").join("Roaming").join("SomePlayer");
    fs::create_dir_all(&appdata_dir).unwrap();
    let app_exe = appdata_dir.join("player.exe");
    fs::write(&app_exe, synthetic_pe(0x8664)).unwrap();
    fs::write(appdata_dir.join("d3dcompiler_47.dll"), b"dx").unwrap();
    assert!(!crate::installer::is_auto_attachable_game_exe(
        &app_exe, 1, 2
    ));

    let electron_dir = root.join("MyElectronApp");
    fs::create_dir_all(&electron_dir).unwrap();
    let electron_exe = electron_dir.join("MyApp.exe");
    fs::write(&electron_exe, synthetic_pe(0x8664)).unwrap();
    fs::write(electron_dir.join("d3dcompiler_47.dll"), b"dx").unwrap();
    assert!(!crate::installer::is_auto_attachable_game_exe(
        &electron_exe,
        1,
        2
    ));

    let _ = fs::remove_dir_all(&root);
}
