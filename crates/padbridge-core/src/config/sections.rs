use crate::config::parser::ProfileBuilder;
use crate::config::values::{
    parse_axis_source, parse_bool, parse_button_source, parse_f32_range, parse_hex_u16,
};
use crate::config::{CURRENT_SCHEMA_VERSION, ConfigError};
use crate::mapping::StickConfig;
use crate::state::{RawAxisId, XboxButton};

pub(super) fn parse_root_key(
    file: &str,
    line: usize,
    key: &str,
    val: &str,
    b: &mut ProfileBuilder,
) -> Result<(), ConfigError> {
    if key != "schema" {
        return Err(ConfigError::new(
            file,
            line,
            format!("Unexpected root key '{key}'; expected 'schema'"),
        ));
    }
    let ver = val
        .parse::<u32>()
        .map_err(|_| ConfigError::new(file, line, format!("Invalid schema version '{val}'")))?;
    if ver == 0 || ver > CURRENT_SCHEMA_VERSION {
        return Err(ConfigError::new(
            file,
            line,
            format!(
                "Unsupported schema version {ver}; supported version is {CURRENT_SCHEMA_VERSION}"
            ),
        ));
    }
    b.schema_seen = Some(ver);
    Ok(())
}

pub(super) fn parse_device_key(
    file: &str,
    line: usize,
    key: &str,
    val: &str,
    b: &mut ProfileBuilder,
) -> Result<(), ConfigError> {
    match key {
        "name" => b.device_name = Some(val.to_string()),
        "vid" => b.device_vid = Some(parse_hex_u16(file, line, "vid", val)?),
        "pid" => b.device_pid = Some(parse_hex_u16(file, line, "pid", val)?),
        "guid" => b.device_guid = val.to_string(),
        _ => {
            return Err(ConfigError::new(
                file,
                line,
                format!("Unknown key '{key}' in [device]"),
            ));
        }
    }
    Ok(())
}

pub(super) fn parse_profile_key(
    file: &str,
    line: usize,
    key: &str,
    val: &str,
    b: &mut ProfileBuilder,
) -> Result<(), ConfigError> {
    match key {
        "name" => b.profile_name = Some(val.to_string()),
        "poll_hz" => {
            let hz = val
                .parse::<u16>()
                .map_err(|_| ConfigError::new(file, line, format!("Invalid poll_hz '{val}'")))?;
            if !matches!(hz, 125 | 250 | 500 | 1000) {
                return Err(ConfigError::new(
                    file,
                    line,
                    format!("poll_hz must be 125, 250, 500, or 1000 (got {hz})"),
                ));
            }
            b.poll_hz = hz;
        }
        _ => {
            return Err(ConfigError::new(
                file,
                line,
                format!("Unknown key '{key}' in [profile]"),
            ));
        }
    }
    Ok(())
}

pub(super) fn parse_button_key(
    file: &str,
    line: usize,
    key: &str,
    val: &str,
    b: &mut ProfileBuilder,
) -> Result<(), ConfigError> {
    let btn = XboxButton::from_config_key(key)
        .ok_or_else(|| ConfigError::new(file, line, format!("Unknown button target '{key}'")))?;
    let src = parse_button_source(file, line, val)?;
    b.buttons.insert(btn, src);
    Ok(())
}

pub(super) fn parse_axis_key(
    file: &str,
    line: usize,
    key: &str,
    val: &str,
    b: &mut ProfileBuilder,
) -> Result<(), ConfigError> {
    let src = parse_axis_source(file, line, val)?;
    match key {
        "left_x" => b.left_x = src,
        "left_y" => b.left_y = src,
        "right_x" => b.right_x = src,
        "right_y" => b.right_y = src,
        "left_trigger" => b.left_trigger = src,
        "right_trigger" => b.right_trigger = src,
        _ => {
            return Err(ConfigError::new(
                file,
                line,
                format!("Unknown axis target '{key}' in [axis]"),
            ));
        }
    }
    Ok(())
}

pub(super) fn parse_pov_key(
    file: &str,
    line: usize,
    key: &str,
    val: &str,
    b: &mut ProfileBuilder,
) -> Result<(), ConfigError> {
    let idx = match key {
        "0" => 0_u8,
        "1" => 1_u8,
        _ => {
            return Err(ConfigError::new(
                file,
                line,
                format!("POV index must be 0 or 1 (got '{key}')"),
            ));
        }
    };
    match val {
        "dpad" => b.dpad_pov = Some(idx),
        "none" => {
            if b.dpad_pov == Some(idx) {
                b.dpad_pov = None;
            }
        }
        _ => {
            return Err(ConfigError::new(
                file,
                line,
                format!("POV value must be 'dpad' or 'none' (got '{val}')"),
            ));
        }
    }
    Ok(())
}

pub(super) fn parse_stick_key(
    file: &str,
    line: usize,
    key: &str,
    val: &str,
    stick: &mut StickConfig,
) -> Result<(), ConfigError> {
    match key {
        "deadzone" => stick.deadzone = parse_f32_range(file, line, "deadzone", val, 0.0, 0.50)?,
        "anti_deadzone" => {
            stick.anti_deadzone = parse_f32_range(file, line, "anti_deadzone", val, 0.0, 0.50)?;
        }
        "curve" => stick.curve = parse_f32_range(file, line, "curve", val, 1.0, 3.0)?,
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

pub(super) fn parse_calibration_key(
    file: &str,
    line: usize,
    axis: RawAxisId,
    key: &str,
    val: &str,
    b: &mut ProfileBuilder,
) -> Result<(), ConfigError> {
    let parsed = val
        .parse::<i32>()
        .map_err(|_| ConfigError::new(file, line, format!("Invalid integer '{val}'")))?;
    let slot = &mut b.cal_partials[axis.index()];
    slot.line = line;
    match key {
        "min" => slot.min = Some(parsed),
        "center" => slot.center = Some(parsed),
        "max" => slot.max = Some(parsed),
        _ => {
            return Err(ConfigError::new(
                file,
                line,
                format!("Unknown calibration key '{key}'"),
            ));
        }
    }
    Ok(())
}
