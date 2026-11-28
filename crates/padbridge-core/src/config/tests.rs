use std::fs;

use crate::calibration::AxisCalibration;
use crate::config::{
    find_matching_profile, find_matching_profile_with_warnings, parse_profile_str,
    profile_filename_for_device, save_profile_file, serialize_profile,
};
use crate::mapping::{MappingProfile, PhysicalSource};
use crate::state::{DeviceInfo, DeviceStatus, RawAxisId, XboxButton};

#[test]
fn parses_prd_example_config() {
    let sample = "\u{FEFF}# profiles/gamepad-generik.padbridge\r\n\
schema = 1\r\n\
\r\n\
[device]\r\n\
name = USB Gamepad\r\n\
vid = 0x0079\r\n\
pid = 0x0006\r\n\
guid = {00000001-0000-0000-0000-504944564944}\r\n\
\r\n\
[profile]\r\n\
name = Default\r\n\
poll_hz = 250\r\n\
\r\n\
[button]\r\n\
a = 0\r\n\
b = 1\r\n\
x = 2\r\n\
y = 3\r\n\
left_shoulder = 4\r\n\
right_shoulder = 5\r\n\
back = 8\r\n\
start = 9\r\n\
left_thumb = 10\r\n\
right_thumb = 11\r\n\
\r\n\
[axis]\r\n\
left_x = x\r\n\
left_y = y,invert\r\n\
right_x = rx\r\n\
right_y = ry\r\n\
left_trigger = button:6\r\n\
right_trigger = button:7\r\n\
\r\n\
[pov]\r\n\
0 = dpad\r\n\
\r\n\
[stick.left]\r\n\
deadzone = 0.10\r\n\
anti_deadzone = 0.0\r\n\
curve = 1.5\r\n\
\r\n\
[stick.right]\r\n\
deadzone = 0.10\r\n\
anti_deadzone = 0.0\r\n\
curve = 1.0\r\n";

    let profile = parse_profile_str("gamepad-generik.padbridge", sample).unwrap();
    assert_eq!(profile.device_name, "USB Gamepad");
    assert_eq!(profile.device_vid, 0x0079);
    assert_eq!(profile.device_pid, 0x0006);
    assert_eq!(profile.poll_hz, 250);
    assert_eq!(
        profile.buttons.get(&XboxButton::A),
        Some(&PhysicalSource::Button(0))
    );
    assert_eq!(
        profile.left_y,
        PhysicalSource::Axis {
            axis: RawAxisId::Y,
            invert: true
        }
    );
    assert_eq!(profile.left_trigger, PhysicalSource::Button(6));
    assert_eq!(profile.dpad_pov, Some(0));
    assert!((profile.left_stick.curve - 1.5).abs() < 0.001);
}

#[test]
fn round_trip_preserves_all_mapping_and_calibration_fields() {
    let mut profile = MappingProfile::default_generic();
    profile.device_name = "Twin USB Gamepad".to_string();
    profile.device_vid = 0x0810;
    profile.device_pid = 0x0001;
    profile.device_guid = "{ADF4B760-C61E-11F0-8001-444553540000}".to_string();
    profile.poll_hz = 500;
    profile.left_x = PhysicalSource::ButtonPair {
        negative: 12,
        positive: 13,
    };
    profile.buttons.insert(
        XboxButton::Guide,
        PhysicalSource::Axis {
            axis: RawAxisId::Slider0,
            invert: true,
        },
    );
    profile.left_stick.invert_x = true;
    profile.calibration.axes[RawAxisId::X.index()] = AxisCalibration {
        min: -32768,
        center: 1200,
        max: 32767,
    };

    let text = serialize_profile(&profile);
    let parsed = parse_profile_str("roundtrip.padbridge", &text).unwrap();
    assert_eq!(parsed, profile);
}

#[test]
fn corrupt_configs_fail_with_file_and_line_without_panic() {
    let cases = [
        ("", 1),
        ("[device]\nname = X\n", 1),
        ("schema = 2\n", 1),
        ("schema = abc\n", 1),
        ("schema = 1\n[unknown]\n", 2),
        ("schema = 1\nbadline\n", 2),
        ("schema = 1\n[device]\nvid = 1234\n", 3),
        ("schema = 1\n[profile]\npoll_hz = 333\n", 3),
        ("schema = 1\n[button]\na = 128\n", 3),
        ("schema = 1\n[stick.left]\ndeadzone = 0.80\n", 3),
        ("schema = 1\n[stick.right]\ncurve = 5.0\n", 3),
        (
            "schema = 1\n[calibration.x]\nmin = 100\ncenter = 50\nmax = 200\n",
            5,
        ),
    ];

    for (bad_text, expected_line) in cases {
        let err = parse_profile_str("corrupt.padbridge", bad_text).unwrap_err();
        assert_eq!(err.file, "corrupt.padbridge");
        assert_eq!(err.line, expected_line, "text: {bad_text:?}");
        assert!(!err.to_string().is_empty());
    }
}

#[test]
fn repo_sample_profile_parses_cleanly() {
    let raw = include_str!("../../../../profiles/gamepad-generik.padbridge");
    let parsed = parse_profile_str("profiles/gamepad-generik.padbridge", raw).unwrap();
    assert_eq!(parsed.device_name, "USB Gamepad");
    assert_eq!(parsed.poll_hz, 250);
}

#[test]
fn save_and_find_matching_profile_works_and_is_portable() {
    let temp_dir =
        std::env::temp_dir().join(format!("padbridge_test_profiles_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);

    let dev_pc1 = DeviceInfo {
        id: "dinput-1".to_string(),
        name: "Twin USB Gamepad".to_string(),
        vid: 0x0810,
        pid: 0x0001,
        guid: "{11111111-2222-3333-4444-555555555555}".to_string(),
        button_count: 12,
        axis_count: 4,
        pov_count: 1,
        supports_ff: false,
        status: DeviceStatus::Connected,
    };

    let mut profile = MappingProfile::for_device(&dev_pc1);
    profile
        .buttons
        .insert(XboxButton::A, PhysicalSource::Button(9));
    let path = temp_dir.join(profile_filename_for_device(&dev_pc1));
    save_profile_file(&path, &profile).unwrap();

    // Exact GUID match on same PC
    let (_, loaded1) = find_matching_profile(&temp_dir, &dev_pc1).unwrap();
    assert_eq!(
        loaded1.buttons.get(&XboxButton::A),
        Some(&PhysicalSource::Button(9))
    );

    // Portable match on another PC where DirectInput assigns a new instance GUID
    let mut dev_pc2 = dev_pc1.clone();
    dev_pc2.guid = "{99999999-8888-7777-6666-555555555555}".to_string();
    let (_, loaded2) = find_matching_profile(&temp_dir, &dev_pc2).unwrap();
    assert_eq!(
        loaded2.buttons.get(&XboxButton::A),
        Some(&PhysicalSource::Button(9))
    );

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn find_matching_profile_reports_corrupt_profile_warnings() {
    let temp_dir =
        std::env::temp_dir().join(format!("padbridge_corrupt_scan_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).unwrap();
    fs::write(temp_dir.join("broken.padbridge"), "schema = 999\n").unwrap();

    let dev = DeviceInfo {
        id: "dinput-1".to_string(),
        name: "Twin USB Gamepad".to_string(),
        vid: 0x0810,
        pid: 0x0001,
        guid: "{11111111-2222-3333-4444-555555555555}".to_string(),
        button_count: 12,
        axis_count: 4,
        pov_count: 1,
        supports_ff: false,
        status: DeviceStatus::Connected,
    };

    let scan = find_matching_profile_with_warnings(&temp_dir, &dev);
    assert!(scan.matched.is_none());
    assert_eq!(scan.warnings.len(), 1);
    assert_eq!(scan.warnings[0].line, 1);
    assert!(scan.warnings[0].file.ends_with("broken.padbridge"));

    let _ = fs::remove_dir_all(&temp_dir);
}
