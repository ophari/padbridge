use crate::calibration::AxisCalibration;
use crate::config::CURRENT_SCHEMA_VERSION;
use crate::mapping::{MappingProfile, PhysicalSource, StickConfig};
use crate::state::RawAxisId;

pub fn serialize_profile(profile: &MappingProfile) -> String {
    let mut out = String::new();
    out.push_str("# PadBridge profile config\n");
    out.push_str(&format!("schema = {CURRENT_SCHEMA_VERSION}\n\n"));

    write_device_section(&mut out, profile);
    write_profile_section(&mut out, profile);
    write_button_section(&mut out, profile);
    write_axis_section(&mut out, profile);
    write_pov_section(&mut out, profile);
    write_stick_section(&mut out, "stick.left", &profile.left_stick);
    write_stick_section(&mut out, "stick.right", &profile.right_stick);
    write_calibration_sections(&mut out, profile);
    out
}

fn write_device_section(out: &mut String, profile: &MappingProfile) {
    out.push_str("[device]\n");
    out.push_str(&format!("name = {}\n", profile.device_name));
    out.push_str(&format!("vid = 0x{:04X}\n", profile.device_vid));
    out.push_str(&format!("pid = 0x{:04X}\n", profile.device_pid));
    if !profile.device_guid.is_empty() {
        out.push_str(&format!("guid = {}\n", profile.device_guid));
    }
}

fn write_profile_section(out: &mut String, profile: &MappingProfile) {
    out.push_str("\n[profile]\n");
    out.push_str(&format!("name = {}\n", profile.name));
    out.push_str(&format!("poll_hz = {}\n", profile.poll_hz));
}

fn write_button_section(out: &mut String, profile: &MappingProfile) {
    out.push_str("\n[button]\n");
    for (btn, src) in &profile.buttons {
        out.push_str(&format!(
            "{} = {}\n",
            btn.to_config_key(),
            format_button_source(*src)
        ));
    }
}

fn write_axis_section(out: &mut String, profile: &MappingProfile) {
    out.push_str("\n[axis]\n");
    let axis_rows = [
        ("left_x", profile.left_x),
        ("left_y", profile.left_y),
        ("right_x", profile.right_x),
        ("right_y", profile.right_y),
        ("left_trigger", profile.left_trigger),
        ("right_trigger", profile.right_trigger),
    ];
    for (key, src) in axis_rows {
        out.push_str(&format!("{key} = {}\n", format_axis_source(src)));
    }
}

fn write_pov_section(out: &mut String, profile: &MappingProfile) {
    out.push_str("\n[pov]\n");
    match profile.dpad_pov {
        Some(idx) if idx <= 1 => out.push_str(&format!("{idx} = dpad\n")),
        _ => out.push_str("0 = none\n"),
    }
}

fn write_stick_section(out: &mut String, section: &str, stick: &StickConfig) {
    out.push_str(&format!("\n[{section}]\n"));
    out.push_str(&format!("deadzone = {:.2}\n", stick.deadzone));
    out.push_str(&format!("anti_deadzone = {:.2}\n", stick.anti_deadzone));
    out.push_str(&format!("curve = {:.2}\n", stick.curve));
    out.push_str(&format!("invert_x = {}\n", stick.invert_x));
    out.push_str(&format!("invert_y = {}\n", stick.invert_y));
}

fn write_calibration_sections(out: &mut String, profile: &MappingProfile) {
    let default_cal = AxisCalibration::default();
    for (idx, &axis) in RawAxisId::ALL.iter().enumerate() {
        let cal = profile.calibration.axes[idx];
        if cal != default_cal {
            out.push_str(&format!("\n[calibration.{}]\n", axis.to_config_name()));
            out.push_str(&format!("min = {}\n", cal.min));
            out.push_str(&format!("center = {}\n", cal.center));
            out.push_str(&format!("max = {}\n", cal.max));
        }
    }
}

fn format_button_source(src: PhysicalSource) -> String {
    match src {
        PhysicalSource::None => "none".to_string(),
        PhysicalSource::Button(idx) => idx.to_string(),
        PhysicalSource::Axis { axis, invert } => {
            if invert {
                format!("axis:{},invert", axis.to_config_name())
            } else {
                format!("axis:{}", axis.to_config_name())
            }
        }
        PhysicalSource::ButtonPair { .. } | PhysicalSource::Pov { .. } => "none".to_string(),
    }
}

fn format_axis_source(src: PhysicalSource) -> String {
    match src {
        PhysicalSource::None => "none".to_string(),
        PhysicalSource::Button(idx) => format!("button:{idx}"),
        PhysicalSource::ButtonPair { negative, positive } => {
            format!("buttons:{negative},{positive}")
        }
        PhysicalSource::Axis { axis, invert } => {
            if invert {
                format!("{},invert", axis.to_config_name())
            } else {
                axis.to_config_name().to_string()
            }
        }
        PhysicalSource::Pov { .. } => "none".to_string(),
    }
}
