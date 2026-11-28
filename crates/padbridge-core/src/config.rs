use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use crate::calibration::{AxisCalibration, DeviceCalibration};
use crate::mapping::{MappingProfile, PhysicalSource, StickConfig};
use crate::state::{DeviceInfo, RawAxisId, XboxButton};

pub const CURRENT_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigError {
    pub file: String,
    pub line: usize,
    pub message: String,
}

impl ConfigError {
    pub fn new(file: impl Into<String>, line: usize, message: impl Into<String>) -> Self {
        Self {
            file: file.into(),
            line,
            message: message.into(),
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.file, self.line, self.message)
    }
}

impl std::error::Error for ConfigError {}

#[derive(Copy, Clone, PartialEq, Eq)]
enum Section {
    Root,
    Device,
    Profile,
    Button,
    Axis,
    Pov,
    StickLeft,
    StickRight,
    Calibration(RawAxisId),
}

pub fn parse_profile_str(file_name: &str, text: &str) -> Result<MappingProfile, ConfigError> {
    let clean = text.strip_prefix('\u{FEFF}').unwrap_or(text);

    let mut section = Section::Root;
    let mut schema_seen: Option<u32> = None;

    let mut device_name: Option<String> = None;
    let mut device_vid: Option<u16> = None;
    let mut device_pid: Option<u16> = None;
    let mut device_guid = String::new();

    let mut profile_name: Option<String> = None;
    let mut poll_hz: u16 = 250;

    let mut buttons: BTreeMap<XboxButton, PhysicalSource> = BTreeMap::new();
    let mut left_x = PhysicalSource::None;
    let mut left_y = PhysicalSource::None;
    let mut right_x = PhysicalSource::None;
    let mut right_y = PhysicalSource::None;
    let mut left_trigger = PhysicalSource::None;
    let mut right_trigger = PhysicalSource::None;
    let mut dpad_pov: Option<u8> = None;

    let mut left_stick = StickConfig::default();
    let mut right_stick = StickConfig::default();
    let mut calibration = DeviceCalibration::default();
    let mut cal_partials: [PartialCalibration; 8] = [PartialCalibration::default(); 8];

    for (idx, raw_line) in clean.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') {
            if schema_seen.is_none() {
                return Err(ConfigError::new(
                    file_name,
                    line_no,
                    "Missing mandatory 'schema = 1' before first section",
                ));
            }
            let sec_name = &line[1..line.len() - 1];
            section = parse_section(file_name, line_no, sec_name)?;
            continue;
        }

        let Some((raw_k, raw_v)) = line.split_once('=') else {
            return Err(ConfigError::new(
                file_name,
                line_no,
                "Expected 'key = value' or '[section]'",
            ));
        };
        let key = raw_k.trim();
        let val = raw_v.trim();
        if key.is_empty() {
            return Err(ConfigError::new(file_name, line_no, "Empty key name"));
        }

        match section {
            Section::Root => {
                if key != "schema" {
                    return Err(ConfigError::new(
                        file_name,
                        line_no,
                        format!("Unexpected root key '{key}'; expected 'schema'"),
                    ));
                }
                let ver = val.parse::<u32>().map_err(|_| {
                    ConfigError::new(
                        file_name,
                        line_no,
                        format!("Invalid schema version '{val}'"),
                    )
                })?;
                if ver == 0 || ver > CURRENT_SCHEMA_VERSION {
                    return Err(ConfigError::new(
                        file_name,
                        line_no,
                        format!(
                            "Unsupported schema version {ver}; supported version is {CURRENT_SCHEMA_VERSION}"
                        ),
                    ));
                }
                schema_seen = Some(ver);
            }
            Section::Device => match key {
                "name" => device_name = Some(val.to_string()),
                "vid" => device_vid = Some(parse_hex_u16(file_name, line_no, "vid", val)?),
                "pid" => device_pid = Some(parse_hex_u16(file_name, line_no, "pid", val)?),
                "guid" => device_guid = val.to_string(),
                _ => {
                    return Err(ConfigError::new(
                        file_name,
                        line_no,
                        format!("Unknown key '{key}' in [device]"),
                    ));
                }
            },
            Section::Profile => match key {
                "name" => profile_name = Some(val.to_string()),
                "poll_hz" => {
                    let hz = val.parse::<u16>().map_err(|_| {
                        ConfigError::new(file_name, line_no, format!("Invalid poll_hz '{val}'"))
                    })?;
                    if !matches!(hz, 125 | 250 | 500 | 1000) {
                        return Err(ConfigError::new(
                            file_name,
                            line_no,
                            format!("poll_hz must be 125, 250, 500, or 1000 (got {hz})"),
                        ));
                    }
                    poll_hz = hz;
                }
                _ => {
                    return Err(ConfigError::new(
                        file_name,
                        line_no,
                        format!("Unknown key '{key}' in [profile]"),
                    ));
                }
            },
            Section::Button => {
                let btn = XboxButton::from_config_key(key).ok_or_else(|| {
                    ConfigError::new(file_name, line_no, format!("Unknown button target '{key}'"))
                })?;
                let src = parse_button_source(file_name, line_no, val)?;
                buttons.insert(btn, src);
            }
            Section::Axis => {
                let src = parse_axis_source(file_name, line_no, val)?;
                match key {
                    "left_x" => left_x = src,
                    "left_y" => left_y = src,
                    "right_x" => right_x = src,
                    "right_y" => right_y = src,
                    "left_trigger" => left_trigger = src,
                    "right_trigger" => right_trigger = src,
                    _ => {
                        return Err(ConfigError::new(
                            file_name,
                            line_no,
                            format!("Unknown axis target '{key}' in [axis]"),
                        ));
                    }
                }
            }
            Section::Pov => {
                let idx = match key {
                    "0" => 0_u8,
                    "1" => 1_u8,
                    _ => {
                        return Err(ConfigError::new(
                            file_name,
                            line_no,
                            format!("POV index must be 0 or 1 (got '{key}')"),
                        ));
                    }
                };
                match val {
                    "dpad" => dpad_pov = Some(idx),
                    "none" => {
                        if dpad_pov == Some(idx) {
                            dpad_pov = None;
                        }
                    }
                    _ => {
                        return Err(ConfigError::new(
                            file_name,
                            line_no,
                            format!("POV value must be 'dpad' or 'none' (got '{val}')"),
                        ));
                    }
                }
            }
            Section::StickLeft => {
                parse_stick_key(file_name, line_no, key, val, &mut left_stick)?;
            }
            Section::StickRight => {
                parse_stick_key(file_name, line_no, key, val, &mut right_stick)?;
            }
            Section::Calibration(axis) => {
                let parsed = val.parse::<i32>().map_err(|_| {
                    ConfigError::new(file_name, line_no, format!("Invalid integer '{val}'"))
                })?;
                let slot = &mut cal_partials[axis.index()];
                slot.line = line_no;
                match key {
                    "min" => slot.min = Some(parsed),
                    "center" => slot.center = Some(parsed),
                    "max" => slot.max = Some(parsed),
                    _ => {
                        return Err(ConfigError::new(
                            file_name,
                            line_no,
                            format!("Unknown calibration key '{key}'"),
                        ));
                    }
                }
            }
        }
    }

    if schema_seen.is_none() {
        return Err(ConfigError::new(
            file_name,
            1,
            "Missing mandatory 'schema = 1'",
        ));
    }

    for (idx, p) in cal_partials.iter().enumerate() {
        if p.has_any() {
            let min = p.min.ok_or_else(|| {
                ConfigError::new(file_name, p.line, "Calibration section missing 'min'")
            })?;
            let center = p.center.ok_or_else(|| {
                ConfigError::new(file_name, p.line, "Calibration section missing 'center'")
            })?;
            let max = p.max.ok_or_else(|| {
                ConfigError::new(file_name, p.line, "Calibration section missing 'max'")
            })?;
            if !(min < center && center < max) {
                return Err(ConfigError::new(
                    file_name,
                    p.line,
                    format!("Calibration requires min < center < max (got {min}, {center}, {max})"),
                ));
            }
            calibration.axes[idx] = AxisCalibration { min, center, max };
        }
    }

    let device_name = device_name
        .ok_or_else(|| ConfigError::new(file_name, 1, "Missing mandatory '[device] name'"))?;
    let device_vid = device_vid
        .ok_or_else(|| ConfigError::new(file_name, 1, "Missing mandatory '[device] vid'"))?;
    let device_pid = device_pid
        .ok_or_else(|| ConfigError::new(file_name, 1, "Missing mandatory '[device] pid'"))?;
    let profile_name = profile_name
        .ok_or_else(|| ConfigError::new(file_name, 1, "Missing mandatory '[profile] name'"))?;

    Ok(MappingProfile {
        name: profile_name,
        device_name,
        device_vid,
        device_pid,
        device_guid,
        poll_hz,
        buttons,
        left_x,
        left_y,
        right_x,
        right_y,
        left_trigger,
        right_trigger,
        dpad_pov,
        left_stick,
        right_stick,
        calibration,
    })
}

pub fn serialize_profile(profile: &MappingProfile) -> String {
    let mut out = String::new();
    out.push_str("# PadBridge profile config\n");
    out.push_str(&format!("schema = {CURRENT_SCHEMA_VERSION}\n\n"));

    out.push_str("[device]\n");
    out.push_str(&format!("name = {}\n", profile.device_name));
    out.push_str(&format!("vid = 0x{:04X}\n", profile.device_vid));
    out.push_str(&format!("pid = 0x{:04X}\n", profile.device_pid));
    if !profile.device_guid.is_empty() {
        out.push_str(&format!("guid = {}\n", profile.device_guid));
    }

    out.push_str("\n[profile]\n");
    out.push_str(&format!("name = {}\n", profile.name));
    out.push_str(&format!("poll_hz = {}\n", profile.poll_hz));

    out.push_str("\n[button]\n");
    for (btn, src) in &profile.buttons {
        out.push_str(&format!(
            "{} = {}\n",
            btn.to_config_key(),
            format_button_source(*src)
        ));
    }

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

    out.push_str("\n[pov]\n");
    match profile.dpad_pov {
        Some(idx) if idx <= 1 => out.push_str(&format!("{idx} = dpad\n")),
        _ => out.push_str("0 = none\n"),
    }

    write_stick_section(&mut out, "stick.left", &profile.left_stick);
    write_stick_section(&mut out, "stick.right", &profile.right_stick);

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

    out
}

pub fn parse_profile_file(path: &Path) -> Result<MappingProfile, ConfigError> {
    let file_label = path.display().to_string();
    let content = fs::read_to_string(path).map_err(|err| {
        ConfigError::new(
            &file_label,
            1,
            format!("Failed to read profile file: {err}"),
        )
    })?;
    parse_profile_str(&file_label, &content)
}

pub fn save_profile_file(path: &Path, profile: &MappingProfile) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create directory: {e}"))?;
    }
    let body = serialize_profile(profile);
    fs::write(path, body).map_err(|e| format!("Failed to write {}: {e}", path.display()))
}

pub fn profile_filename_for_device(dev: &DeviceInfo) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in dev.name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() {
        slug.push_str("controller");
    }

    let guid_tag: String = dev
        .guid
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .take(8)
        .collect::<String>()
        .to_ascii_lowercase();

    if guid_tag.is_empty() {
        format!("{slug}-{:04x}-{:04x}.padbridge", dev.vid, dev.pid)
    } else {
        format!(
            "{slug}-{:04x}-{:04x}-{guid_tag}.padbridge",
            dev.vid, dev.pid
        )
    }
}

#[derive(Clone, Debug)]
pub struct ProfileScanResult {
    pub matched: Option<(PathBuf, MappingProfile)>,
    pub warnings: Vec<ConfigError>,
}

pub fn find_matching_profile_with_warnings(dir: &Path, dev: &DeviceInfo) -> ProfileScanResult {
    let mut warnings = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return ProfileScanResult {
            matched: None,
            warnings,
        };
    };
    let mut best: Option<(u8, PathBuf, MappingProfile)> = None;

    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("padbridge") {
            continue;
        }
        let profile = match parse_profile_file(&path) {
            Ok(p) => p,
            Err(err) => {
                warnings.push(err);
                continue;
            }
        };

        let score = if !dev.guid.is_empty()
            && !profile.device_guid.is_empty()
            && profile.device_guid.eq_ignore_ascii_case(&dev.guid)
        {
            3
        } else if profile.device_vid == dev.vid
            && profile.device_pid == dev.pid
            && profile.device_name.eq_ignore_ascii_case(&dev.name)
        {
            2
        } else if dev.vid != 0 && profile.device_vid == dev.vid && profile.device_pid == dev.pid {
            1
        } else {
            0
        };

        if score > 0 && best.as_ref().is_none_or(|(best_s, _, _)| score > *best_s) {
            best = Some((score, path, profile));
        }
    }

    ProfileScanResult {
        matched: best.map(|(_, path, profile)| (path, profile)),
        warnings,
    }
}

pub fn find_matching_profile(dir: &Path, dev: &DeviceInfo) -> Option<(PathBuf, MappingProfile)> {
    find_matching_profile_with_warnings(dir, dev).matched
}

#[derive(Copy, Clone, Default)]
struct PartialCalibration {
    line: usize,
    min: Option<i32>,
    center: Option<i32>,
    max: Option<i32>,
}

impl PartialCalibration {
    const fn has_any(&self) -> bool {
        self.min.is_some() || self.center.is_some() || self.max.is_some()
    }
}

fn parse_section(file: &str, line: usize, name: &str) -> Result<Section, ConfigError> {
    match name {
        "device" => Ok(Section::Device),
        "profile" => Ok(Section::Profile),
        "button" => Ok(Section::Button),
        "axis" => Ok(Section::Axis),
        "pov" => Ok(Section::Pov),
        "stick.left" => Ok(Section::StickLeft),
        "stick.right" => Ok(Section::StickRight),
        _ => {
            if let Some(axis_name) = name.strip_prefix("calibration.")
                && let Some(axis) = RawAxisId::from_config_name(axis_name)
            {
                return Ok(Section::Calibration(axis));
            }
            Err(ConfigError::new(
                file,
                line,
                format!("Unknown section '[{name}]'"),
            ))
        }
    }
}

fn parse_hex_u16(file: &str, line: usize, field: &str, val: &str) -> Result<u16, ConfigError> {
    let hex = val
        .strip_prefix("0x")
        .or_else(|| val.strip_prefix("0X"))
        .ok_or_else(|| {
            ConfigError::new(
                file,
                line,
                format!("{field} must be hex 0xHHHH (got '{val}')"),
            )
        })?;
    u16::from_str_radix(hex, 16)
        .map_err(|_| ConfigError::new(file, line, format!("Invalid hex {field} '{val}'")))
}

fn parse_button_index(file: &str, line: usize, raw: &str) -> Result<u8, ConfigError> {
    let idx = raw.parse::<u8>().map_err(|_| {
        ConfigError::new(file, line, format!("Invalid button index '{raw}' (0..127)"))
    })?;
    if idx >= 128 {
        return Err(ConfigError::new(
            file,
            line,
            format!("Button index {idx} out of range (must be 0..127)"),
        ));
    }
    Ok(idx)
}

fn parse_axis_spec(file: &str, line: usize, raw: &str) -> Result<(RawAxisId, bool), ConfigError> {
    let mut parts = raw.split(',').map(str::trim);
    let axis_name = parts.next().unwrap_or("");
    let axis = RawAxisId::from_config_name(axis_name)
        .ok_or_else(|| ConfigError::new(file, line, format!("Unknown axis name '{axis_name}'")))?;

    let invert = match parts.next() {
        None => false,
        Some("invert") => true,
        Some(other) => {
            return Err(ConfigError::new(
                file,
                line,
                format!("Unexpected axis modifier '{other}'"),
            ));
        }
    };
    if parts.next().is_some() {
        return Err(ConfigError::new(
            file,
            line,
            "Too many comma-separated modifiers on axis",
        ));
    }
    Ok((axis, invert))
}

fn parse_button_source(file: &str, line: usize, val: &str) -> Result<PhysicalSource, ConfigError> {
    if val == "none" {
        return Ok(PhysicalSource::None);
    }
    if let Some(axis_spec) = val.strip_prefix("axis:") {
        let (axis, invert) = parse_axis_spec(file, line, axis_spec)?;
        return Ok(PhysicalSource::Axis { axis, invert });
    }
    let idx = parse_button_index(file, line, val)?;
    Ok(PhysicalSource::Button(idx))
}

fn parse_axis_source(file: &str, line: usize, val: &str) -> Result<PhysicalSource, ConfigError> {
    if val == "none" {
        return Ok(PhysicalSource::None);
    }
    if let Some(btn_str) = val.strip_prefix("button:") {
        let idx = parse_button_index(file, line, btn_str.trim())?;
        return Ok(PhysicalSource::Button(idx));
    }
    if let Some(pair_str) = val.strip_prefix("buttons:") {
        let Some((neg_s, pos_s)) = pair_str.split_once(',') else {
            return Err(ConfigError::new(
                file,
                line,
                "Expected 'buttons:<neg>,<pos>'",
            ));
        };
        let negative = parse_button_index(file, line, neg_s.trim())?;
        let positive = parse_button_index(file, line, pos_s.trim())?;
        return Ok(PhysicalSource::ButtonPair { negative, positive });
    }
    let (axis, invert) = parse_axis_spec(file, line, val)?;
    Ok(PhysicalSource::Axis { axis, invert })
}

fn parse_stick_key(
    file: &str,
    line: usize,
    key: &str,
    val: &str,
    stick: &mut StickConfig,
) -> Result<(), ConfigError> {
    match key {
        "deadzone" => {
            let v = parse_f32_range(file, line, "deadzone", val, 0.0, 0.50)?;
            stick.deadzone = v;
        }
        "anti_deadzone" => {
            let v = parse_f32_range(file, line, "anti_deadzone", val, 0.0, 0.50)?;
            stick.anti_deadzone = v;
        }
        "curve" => {
            let v = parse_f32_range(file, line, "curve", val, 1.0, 3.0)?;
            stick.curve = v;
        }
        "invert_x" => stick.invert_x = parse_bool(file, line, val)?,
        "invert_y" => stick.invert_y = parse_bool(file, line, val)?,
        _ => {
            return Err(ConfigError::new(
                file,
                line,
                format!("Unknown stick key '{key}'"),
            ));
        }
    }
    Ok(())
}

fn parse_f32_range(
    file: &str,
    line: usize,
    field: &str,
    val: &str,
    min: f32,
    max: f32,
) -> Result<f32, ConfigError> {
    let parsed = val
        .parse::<f32>()
        .map_err(|_| ConfigError::new(file, line, format!("Invalid float for {field}: '{val}'")))?;
    if !parsed.is_finite() || parsed < min || parsed > max {
        return Err(ConfigError::new(
            file,
            line,
            format!("{field} must be between {min} and {max} (got {parsed})"),
        ));
    }
    Ok(parsed)
}

fn parse_bool(file: &str, line: usize, val: &str) -> Result<bool, ConfigError> {
    match val {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(ConfigError::new(
            file,
            line,
            format!("Expected 'true' or 'false' (got '{val}')"),
        )),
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

fn write_stick_section(out: &mut String, section: &str, stick: &StickConfig) {
    out.push_str(&format!("\n[{section}]\n"));
    out.push_str(&format!("deadzone = {:.2}\n", stick.deadzone));
    out.push_str(&format!("anti_deadzone = {:.2}\n", stick.anti_deadzone));
    out.push_str(&format!("curve = {:.2}\n", stick.curve));
    out.push_str(&format!("invert_x = {}\n", stick.invert_x));
    out.push_str(&format!("invert_y = {}\n", stick.invert_y));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::DeviceStatus;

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
        let raw = include_str!("../../../profiles/gamepad-generik.padbridge");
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
}
