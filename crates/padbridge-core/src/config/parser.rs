use std::collections::BTreeMap;

use crate::calibration::{AxisCalibration, DeviceCalibration};
use crate::config::ConfigError;
use crate::config::sections::{
    parse_axis_key, parse_button_key, parse_calibration_key, parse_device_key, parse_pov_key,
    parse_profile_key, parse_root_key, parse_stick_key,
};
use crate::mapping::{MappingProfile, PhysicalSource, StickConfig};
use crate::state::{RawAxisId, XboxButton};

#[derive(Copy, Clone, PartialEq, Eq)]
pub(super) enum Section {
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

#[derive(Copy, Clone, Default)]
pub(super) struct PartialCalibration {
    pub(super) line: usize,
    pub(super) min: Option<i32>,
    pub(super) center: Option<i32>,
    pub(super) max: Option<i32>,
}

impl PartialCalibration {
    const fn has_any(&self) -> bool {
        self.min.is_some() || self.center.is_some() || self.max.is_some()
    }
}

pub(super) struct ProfileBuilder {
    pub(super) schema_seen: Option<u32>,
    pub(super) device_name: Option<String>,
    pub(super) device_vid: Option<u16>,
    pub(super) device_pid: Option<u16>,
    pub(super) device_guid: String,
    pub(super) profile_name: Option<String>,
    pub(super) poll_hz: u16,
    pub(super) buttons: BTreeMap<XboxButton, PhysicalSource>,
    pub(super) left_x: PhysicalSource,
    pub(super) left_y: PhysicalSource,
    pub(super) right_x: PhysicalSource,
    pub(super) right_y: PhysicalSource,
    pub(super) left_trigger: PhysicalSource,
    pub(super) right_trigger: PhysicalSource,
    pub(super) dpad_pov: Option<u8>,
    pub(super) left_stick: StickConfig,
    pub(super) right_stick: StickConfig,
    pub(super) cal_partials: [PartialCalibration; 8],
}

impl Default for ProfileBuilder {
    fn default() -> Self {
        Self {
            schema_seen: None,
            device_name: None,
            device_vid: None,
            device_pid: None,
            device_guid: String::new(),
            profile_name: None,
            poll_hz: 250,
            buttons: BTreeMap::new(),
            left_x: PhysicalSource::None,
            left_y: PhysicalSource::None,
            right_x: PhysicalSource::None,
            right_y: PhysicalSource::None,
            left_trigger: PhysicalSource::None,
            right_trigger: PhysicalSource::None,
            dpad_pov: None,
            left_stick: StickConfig::default(),
            right_stick: StickConfig::default(),
            cal_partials: [PartialCalibration::default(); 8],
        }
    }
}

pub fn parse_profile_str(file_name: &str, text: &str) -> Result<MappingProfile, ConfigError> {
    let clean = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut section = Section::Root;
    let mut builder = ProfileBuilder::default();

    for (idx, raw_line) in clean.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        parse_line(file_name, line_no, line, &mut section, &mut builder)?;
    }

    builder.finish(file_name)
}

fn parse_line(
    file_name: &str,
    line_no: usize,
    line: &str,
    section: &mut Section,
    builder: &mut ProfileBuilder,
) -> Result<(), ConfigError> {
    if line.starts_with('[') && line.ends_with(']') {
        if builder.schema_seen.is_none() {
            return Err(ConfigError::new(
                file_name,
                line_no,
                "Missing mandatory 'schema = 1' before first section",
            ));
        }
        let sec_name = &line[1..line.len() - 1];
        *section = parse_section(file_name, line_no, sec_name)?;
        return Ok(());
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

    apply_section_entry(file_name, line_no, *section, key, val, builder)
}

fn apply_section_entry(
    file: &str,
    line: usize,
    section: Section,
    key: &str,
    val: &str,
    b: &mut ProfileBuilder,
) -> Result<(), ConfigError> {
    match section {
        Section::Root => parse_root_key(file, line, key, val, b),
        Section::Device => parse_device_key(file, line, key, val, b),
        Section::Profile => parse_profile_key(file, line, key, val, b),
        Section::Button => parse_button_key(file, line, key, val, b),
        Section::Axis => parse_axis_key(file, line, key, val, b),
        Section::Pov => parse_pov_key(file, line, key, val, b),
        Section::StickLeft => parse_stick_key(file, line, key, val, &mut b.left_stick),
        Section::StickRight => parse_stick_key(file, line, key, val, &mut b.right_stick),
        Section::Calibration(axis) => parse_calibration_key(file, line, axis, key, val, b),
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

impl ProfileBuilder {
    fn finish(self, file_name: &str) -> Result<MappingProfile, ConfigError> {
        if self.schema_seen.is_none() {
            return Err(ConfigError::new(
                file_name,
                1,
                "Missing mandatory 'schema = 1'",
            ));
        }

        let calibration = finalize_calibrations(file_name, &self.cal_partials)?;
        let device_name = self
            .device_name
            .ok_or_else(|| ConfigError::new(file_name, 1, "Missing mandatory '[device] name'"))?;
        let device_vid = self
            .device_vid
            .ok_or_else(|| ConfigError::new(file_name, 1, "Missing mandatory '[device] vid'"))?;
        let device_pid = self
            .device_pid
            .ok_or_else(|| ConfigError::new(file_name, 1, "Missing mandatory '[device] pid'"))?;
        let profile_name = self
            .profile_name
            .ok_or_else(|| ConfigError::new(file_name, 1, "Missing mandatory '[profile] name'"))?;

        Ok(MappingProfile {
            name: profile_name,
            device_name,
            device_vid,
            device_pid,
            device_guid: self.device_guid,
            poll_hz: self.poll_hz,
            buttons: self.buttons,
            left_x: self.left_x,
            left_y: self.left_y,
            right_x: self.right_x,
            right_y: self.right_y,
            left_trigger: self.left_trigger,
            right_trigger: self.right_trigger,
            dpad_pov: self.dpad_pov,
            left_stick: self.left_stick,
            right_stick: self.right_stick,
            calibration,
        })
    }
}

fn finalize_calibrations(
    file_name: &str,
    partials: &[PartialCalibration; 8],
) -> Result<DeviceCalibration, ConfigError> {
    let mut calibration = DeviceCalibration::default();
    for (idx, p) in partials.iter().enumerate() {
        if !p.has_any() {
            continue;
        }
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
    Ok(calibration)
}
