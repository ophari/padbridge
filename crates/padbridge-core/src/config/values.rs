use crate::config::ConfigError;
use crate::mapping::PhysicalSource;
use crate::state::RawAxisId;

pub(super) fn parse_hex_u16(
    file: &str,
    line: usize,
    field: &str,
    val: &str,
) -> Result<u16, ConfigError> {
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

pub(super) fn parse_button_index(file: &str, line: usize, raw: &str) -> Result<u8, ConfigError> {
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

pub(super) fn parse_axis_spec(
    file: &str,
    line: usize,
    raw: &str,
) -> Result<(RawAxisId, bool), ConfigError> {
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

pub(super) fn parse_button_source(
    file: &str,
    line: usize,
    val: &str,
) -> Result<PhysicalSource, ConfigError> {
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

pub(super) fn parse_axis_source(
    file: &str,
    line: usize,
    val: &str,
) -> Result<PhysicalSource, ConfigError> {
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

pub(super) fn parse_f32_range(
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

pub(super) fn parse_bool(file: &str, line: usize, val: &str) -> Result<bool, ConfigError> {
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
