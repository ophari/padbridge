use std::collections::BTreeMap;

use crate::calibration::DeviceCalibration;
use crate::state::{DeviceInfo, RawAxisId, RawInputState, XboxButton, XboxGamepadState};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PhysicalSource {
    None,
    Button(u8),
    Axis { axis: RawAxisId, invert: bool },
    ButtonPair { negative: u8, positive: u8 },
    Pov { index: u8 },
}

impl PhysicalSource {
    pub fn describe(&self) -> String {
        match self {
            PhysicalSource::None => "Unassigned".to_string(),
            PhysicalSource::Button(idx) => format!("Button {}", idx + 1),
            PhysicalSource::Axis { axis, invert } => {
                if *invert {
                    format!("Axis {} (Inverted)", axis.label())
                } else {
                    format!("Axis {}", axis.label())
                }
            }
            PhysicalSource::ButtonPair { negative, positive } => {
                format!("Buttons {} / {}", negative + 1, positive + 1)
            }
            PhysicalSource::Pov { index } => format!("POV Hat {}", index + 1),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct StickConfig {
    pub deadzone: f32,
    pub anti_deadzone: f32,
    pub curve: f32,
    pub invert_x: bool,
    pub invert_y: bool,
}

impl Default for StickConfig {
    fn default() -> Self {
        Self {
            deadzone: 0.08,
            anti_deadzone: 0.0,
            curve: 1.0,
            invert_x: false,
            invert_y: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MappingProfile {
    pub name: String,
    pub device_name: String,
    pub device_vid: u16,
    pub device_pid: u16,
    pub device_guid: String,
    pub poll_hz: u16,
    pub buttons: BTreeMap<XboxButton, PhysicalSource>,
    pub left_x: PhysicalSource,
    pub left_y: PhysicalSource,
    pub right_x: PhysicalSource,
    pub right_y: PhysicalSource,
    pub left_trigger: PhysicalSource,
    pub right_trigger: PhysicalSource,
    pub dpad_pov: Option<u8>,
    pub left_stick: StickConfig,
    pub right_stick: StickConfig,
    pub calibration: DeviceCalibration,
}

impl MappingProfile {
    pub fn default_generic() -> Self {
        let mut buttons = BTreeMap::new();
        buttons.insert(XboxButton::A, PhysicalSource::Button(0));
        buttons.insert(XboxButton::B, PhysicalSource::Button(1));
        buttons.insert(XboxButton::X, PhysicalSource::Button(2));
        buttons.insert(XboxButton::Y, PhysicalSource::Button(3));
        buttons.insert(XboxButton::LeftShoulder, PhysicalSource::Button(4));
        buttons.insert(XboxButton::RightShoulder, PhysicalSource::Button(5));
        buttons.insert(XboxButton::Back, PhysicalSource::Button(8));
        buttons.insert(XboxButton::Start, PhysicalSource::Button(9));
        buttons.insert(XboxButton::LeftThumb, PhysicalSource::Button(10));
        buttons.insert(XboxButton::RightThumb, PhysicalSource::Button(11));
        buttons.insert(XboxButton::Guide, PhysicalSource::Button(12));

        Self {
            name: "Default".to_string(),
            device_name: "USB Gamepad".to_string(),
            device_vid: 0,
            device_pid: 0,
            device_guid: String::new(),
            poll_hz: 500,
            buttons,
            left_x: PhysicalSource::Axis {
                axis: RawAxisId::X,
                invert: false,
            },
            left_y: PhysicalSource::Axis {
                axis: RawAxisId::Y,
                invert: true,
            },
            right_x: PhysicalSource::Axis {
                axis: RawAxisId::Rx,
                invert: false,
            },
            right_y: PhysicalSource::Axis {
                axis: RawAxisId::Ry,
                invert: true,
            },
            left_trigger: PhysicalSource::Button(6),
            right_trigger: PhysicalSource::Button(7),
            dpad_pov: Some(0),
            left_stick: StickConfig::default(),
            right_stick: StickConfig::default(),
            calibration: DeviceCalibration::default(),
        }
    }

    pub fn for_device(dev: &DeviceInfo) -> Self {
        let mut profile = Self::default_generic();
        profile.device_name = dev.name.clone();
        profile.device_vid = dev.vid;
        profile.device_pid = dev.pid;
        profile.device_guid = dev.guid.clone();

        // Smart out-of-the-box layout for Twin USB Gamepad (0810:0001 / 0079:0006)
        // and generic 4-axis PS2-style DualShock DirectInput adapters (axes X, Y, Z, Rz).
        let is_twin_ps_clone = (dev.vid == 0x0810 && dev.pid == 0x0001)
            || (dev.vid == 0x0079 && dev.pid == 0x0006)
            || dev.name.to_ascii_lowercase().contains("twin usb");
        if is_twin_ps_clone {
            profile
                .buttons
                .insert(XboxButton::Y, PhysicalSource::Button(0));
            profile
                .buttons
                .insert(XboxButton::B, PhysicalSource::Button(1));
            profile
                .buttons
                .insert(XboxButton::A, PhysicalSource::Button(2));
            profile
                .buttons
                .insert(XboxButton::X, PhysicalSource::Button(3));
            profile.left_trigger = PhysicalSource::Button(4);
            profile.right_trigger = PhysicalSource::Button(5);
            profile
                .buttons
                .insert(XboxButton::LeftShoulder, PhysicalSource::Button(6));
            profile
                .buttons
                .insert(XboxButton::RightShoulder, PhysicalSource::Button(7));
            profile
                .buttons
                .insert(XboxButton::Back, PhysicalSource::Button(8));
            profile
                .buttons
                .insert(XboxButton::Start, PhysicalSource::Button(9));
            profile
                .buttons
                .insert(XboxButton::LeftThumb, PhysicalSource::Button(10));
            profile
                .buttons
                .insert(XboxButton::RightThumb, PhysicalSource::Button(11));
            profile.right_x = PhysicalSource::Axis {
                axis: RawAxisId::Rz,
                invert: false,
            };
            profile.right_y = PhysicalSource::Axis {
                axis: RawAxisId::Z,
                invert: true,
            };
        } else if dev.axis_count == 4 {
            profile.right_x = PhysicalSource::Axis {
                axis: RawAxisId::Z,
                invert: false,
            };
            profile.right_y = PhysicalSource::Axis {
                axis: RawAxisId::Rz,
                invert: true,
            };
        }

        profile
    }

    pub fn clear_source(&mut self, source: PhysicalSource) {
        if source == PhysicalSource::None {
            return;
        }
        let matches = |candidate: &PhysicalSource| -> bool {
            match (candidate, source) {
                (PhysicalSource::Button(a), PhysicalSource::Button(b)) => *a == b,
                (PhysicalSource::Axis { axis: a, .. }, PhysicalSource::Axis { axis: b, .. }) => {
                    *a == b
                }
                (PhysicalSource::Pov { index: a }, PhysicalSource::Pov { index: b }) => *a == b,
                (a, b) => *a == b,
            }
        };

        for val in self.buttons.values_mut() {
            if matches(val) {
                *val = PhysicalSource::None;
            }
        }
        for slot in [
            &mut self.left_x,
            &mut self.left_y,
            &mut self.right_x,
            &mut self.right_y,
            &mut self.left_trigger,
            &mut self.right_trigger,
        ] {
            if matches(slot) {
                *slot = PhysicalSource::None;
            }
        }
        if let PhysicalSource::Pov { index } = source
            && self.dpad_pov == Some(index)
        {
            self.dpad_pov = None;
        }
    }
}

pub fn apply_stick_axis(raw: i32, cfg: &StickConfig, invert: bool) -> i16 {
    let clamped = raw.clamp(-32768, 32767);
    let norm = if clamped < 0 {
        clamped as f32 / 32768.0
    } else {
        clamped as f32 / 32767.0
    };

    let mag = norm.abs();
    let dz = cfg.deadzone.clamp(0.0, 0.50);
    if mag <= dz {
        return 0;
    }

    let scaled = ((mag - dz) / (1.0 - dz)).clamp(0.0, 1.0);
    let curved = scaled.powf(cfg.curve.clamp(1.0, 3.0));
    let ad = cfg.anti_deadzone.clamp(0.0, 0.50);
    let out_mag = (ad + curved * (1.0 - ad)).clamp(0.0, 1.0);

    let sign = if norm < 0.0 { -1.0 } else { 1.0 };
    let signed = if invert {
        -sign * out_mag
    } else {
        sign * out_mag
    };

    if signed < 0.0 {
        (signed * 32768.0).round().clamp(-32768.0, 0.0) as i16
    } else {
        (signed * 32767.0).round().clamp(0.0, 32767.0) as i16
    }
}

/// Applies a 2D radial (circular) deadzone, response curve, and anti-deadzone to a stick pair
/// so diagonal aiming angles are preserved smoothly without axial snapping.
pub fn apply_stick_2d(
    raw_x: i32,
    raw_y: i32,
    cfg: &StickConfig,
    invert_x: bool,
    invert_y: bool,
) -> (i16, i16) {
    let norm = |raw: i32, inv: bool| -> f32 {
        let clamped = raw.clamp(-32768, 32767);
        let v = if clamped < 0 {
            clamped as f32 / 32768.0
        } else {
            clamped as f32 / 32767.0
        };
        if inv { -v } else { v }
    };

    let nx = norm(raw_x, invert_x);
    let ny = norm(raw_y, invert_y);
    let mag = nx.hypot(ny);
    let dz = cfg.deadzone.clamp(0.0, 0.50);
    if mag <= dz || mag == 0.0 {
        return (0, 0);
    }

    let eff_mag = mag.min(1.0);
    let scaled = ((eff_mag - dz) / (1.0 - dz)).clamp(0.0, 1.0);
    let curved = scaled.powf(cfg.curve.clamp(0.5, 3.0));
    let ad = cfg.anti_deadzone.clamp(0.0, 0.50);
    let out_mag = (ad + curved * (1.0 - ad)).clamp(0.0, 1.0);
    let gain = out_mag / eff_mag;

    let to_i16 = |v: f32| -> i16 {
        let c = v.clamp(-1.0, 1.0);
        if c < 0.0 {
            (c * 32768.0).round().clamp(-32768.0, 0.0) as i16
        } else {
            (c * 32767.0).round().clamp(0.0, 32767.0) as i16
        }
    };
    (to_i16(nx * gain), to_i16(ny * gain))
}

pub fn pov_to_dpad_mask(pov: i32) -> u16 {
    if !(0..36000).contains(&pov) {
        return 0;
    }

    let sector = ((pov + 2250) / 4500) % 8;
    match sector {
        0 => XboxButton::DpadUp.bitmask(),
        1 => XboxButton::DpadUp.bitmask() | XboxButton::DpadRight.bitmask(),
        2 => XboxButton::DpadRight.bitmask(),
        3 => XboxButton::DpadDown.bitmask() | XboxButton::DpadRight.bitmask(),
        4 => XboxButton::DpadDown.bitmask(),
        5 => XboxButton::DpadDown.bitmask() | XboxButton::DpadLeft.bitmask(),
        6 => XboxButton::DpadLeft.bitmask(),
        7 => XboxButton::DpadUp.bitmask() | XboxButton::DpadLeft.bitmask(),
        _ => 0,
    }
}

fn button_pressed(raw: &RawInputState, index: u8) -> bool {
    raw.buttons.get(index as usize).copied().unwrap_or(false)
}

fn read_button_source(raw: &RawInputState, source: &PhysicalSource) -> bool {
    match *source {
        PhysicalSource::Button(idx) => button_pressed(raw, idx),
        PhysicalSource::Axis { axis, invert } => {
            let val = raw.axes[axis.index()];
            if invert { val < -16384 } else { val > 16384 }
        }
        _ => false,
    }
}

fn read_raw_axis_source(raw: &RawInputState, source: &PhysicalSource) -> (i32, bool) {
    match *source {
        PhysicalSource::Axis { axis, invert } => (raw.axes[axis.index()], invert),
        PhysicalSource::ButtonPair { negative, positive } => {
            let neg = button_pressed(raw, negative);
            let pos = button_pressed(raw, positive);
            let val = match (neg, pos) {
                (true, false) => -32768,
                (false, true) => 32767,
                _ => 0,
            };
            (val, false)
        }
        PhysicalSource::Button(idx) => {
            let val = if button_pressed(raw, idx) { 32767 } else { 0 };
            (val, false)
        }
        PhysicalSource::None | PhysicalSource::Pov { .. } => (0, false),
    }
}

fn read_trigger_source(raw: &RawInputState, source: &PhysicalSource) -> u8 {
    match *source {
        PhysicalSource::Button(idx) => {
            if button_pressed(raw, idx) {
                255
            } else {
                0
            }
        }
        PhysicalSource::Axis { axis, invert } => {
            let val = raw.axes[axis.index()].clamp(-32768, 32767);
            let normalized = if invert {
                ((-val) as f32 + 32768.0) / 65535.0
            } else {
                (val as f32 + 32768.0) / 65535.0
            };
            (normalized.clamp(0.0, 1.0) * 255.0).round() as u8
        }
        PhysicalSource::ButtonPair { positive, .. } => {
            if button_pressed(raw, positive) {
                255
            } else {
                0
            }
        }
        PhysicalSource::None | PhysicalSource::Pov { .. } => 0,
    }
}

pub fn map_input(raw: &RawInputState, profile: &MappingProfile) -> XboxGamepadState {
    let mut out = XboxGamepadState::default();

    for (&xbox_btn, source) in &profile.buttons {
        if read_button_source(raw, source) {
            out.set_button(xbox_btn, true);
        }
    }

    if let Some(pov_idx) = profile.dpad_pov
        && let Some(&pov_val) = raw.povs.get(pov_idx as usize)
    {
        out.buttons |= pov_to_dpad_mask(pov_val);
    }

    let (lx_raw, lx_src_inv) = read_raw_axis_source(raw, &profile.left_x);
    let (ly_raw, ly_src_inv) = read_raw_axis_source(raw, &profile.left_y);
    let (rx_raw, rx_src_inv) = read_raw_axis_source(raw, &profile.right_x);
    let (ry_raw, ry_src_inv) = read_raw_axis_source(raw, &profile.right_y);

    let (lx, ly) = apply_stick_2d(
        lx_raw,
        ly_raw,
        &profile.left_stick,
        lx_src_inv ^ profile.left_stick.invert_x,
        ly_src_inv ^ profile.left_stick.invert_y,
    );
    let (rx, ry) = apply_stick_2d(
        rx_raw,
        ry_raw,
        &profile.right_stick,
        rx_src_inv ^ profile.right_stick.invert_x,
        ry_src_inv ^ profile.right_stick.invert_y,
    );
    out.thumb_lx = lx;
    out.thumb_ly = ly;
    out.thumb_rx = rx;
    out.thumb_ry = ry;

    out.left_trigger = read_trigger_source(raw, &profile.left_trigger);
    out.right_trigger = read_trigger_source(raw, &profile.right_trigger);

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_bitmasks_match_xinput_contract() {
        assert_eq!(XboxButton::DpadUp.bitmask(), 0x0001);
        assert_eq!(XboxButton::DpadDown.bitmask(), 0x0002);
        assert_eq!(XboxButton::DpadLeft.bitmask(), 0x0004);
        assert_eq!(XboxButton::DpadRight.bitmask(), 0x0008);
        assert_eq!(XboxButton::Start.bitmask(), 0x0010);
        assert_eq!(XboxButton::Back.bitmask(), 0x0020);
        assert_eq!(XboxButton::LeftThumb.bitmask(), 0x0040);
        assert_eq!(XboxButton::RightThumb.bitmask(), 0x0080);
        assert_eq!(XboxButton::LeftShoulder.bitmask(), 0x0100);
        assert_eq!(XboxButton::RightShoulder.bitmask(), 0x0200);
        assert_eq!(XboxButton::Guide.bitmask(), 0x0400);
        assert_eq!(XboxButton::A.bitmask(), 0x1000);
        assert_eq!(XboxButton::B.bitmask(), 0x2000);
        assert_eq!(XboxButton::X.bitmask(), 0x4000);
        assert_eq!(XboxButton::Y.bitmask(), 0x8000);
    }

    #[test]
    fn deadzone_zeros_small_deflections() {
        let cfg = StickConfig {
            deadzone: 0.20,
            anti_deadzone: 0.0,
            curve: 1.0,
            ..Default::default()
        };
        assert_eq!(apply_stick_axis(0, &cfg, false), 0);
        assert_eq!(apply_stick_axis(6000, &cfg, false), 0);
        assert_eq!(apply_stick_axis(-6000, &cfg, false), 0);
        assert!(apply_stick_axis(10000, &cfg, false) > 0);
    }

    #[test]
    fn anti_deadzone_boosts_just_above_deadzone() {
        let base_cfg = StickConfig {
            deadzone: 0.10,
            anti_deadzone: 0.0,
            curve: 1.0,
            ..Default::default()
        };
        let boosted_cfg = StickConfig {
            deadzone: 0.10,
            anti_deadzone: 0.25,
            curve: 1.0,
            ..Default::default()
        };
        let base = apply_stick_axis(4000, &base_cfg, false);
        let boosted = apply_stick_axis(4000, &boosted_cfg, false);
        assert!(boosted > base);
        assert!(boosted >= 8000);
    }

    #[test]
    fn curve_and_invert_behave_as_expected() {
        let linear = StickConfig {
            deadzone: 0.0,
            anti_deadzone: 0.0,
            curve: 1.0,
            ..Default::default()
        };
        let squared = StickConfig {
            deadzone: 0.0,
            anti_deadzone: 0.0,
            curve: 2.0,
            ..Default::default()
        };
        let mid_lin = apply_stick_axis(16384, &linear, false);
        let mid_sq = apply_stick_axis(16384, &squared, false);
        assert!(mid_sq < mid_lin);
        assert_eq!(apply_stick_axis(16384, &linear, true), -16385);
        assert_eq!(apply_stick_axis(32767, &linear, true), -32768);
        assert_eq!(apply_stick_axis(-32768, &linear, true), 32767);
    }

    #[test]
    fn button_pair_and_trigger_mapping() {
        let mut profile = MappingProfile::default_generic();
        profile.left_x = PhysicalSource::ButtonPair {
            negative: 20,
            positive: 21,
        };
        profile.left_trigger = PhysicalSource::Button(6);

        let mut raw = RawInputState::default();
        raw.buttons[20] = true;
        raw.buttons[6] = true;
        let state = map_input(&raw, &profile);
        assert_eq!(state.thumb_lx, -32768);
        assert_eq!(state.left_trigger, 255);

        raw.buttons[20] = false;
        raw.buttons[21] = true;
        raw.buttons[6] = false;
        let state = map_input(&raw, &profile);
        assert_eq!(state.thumb_lx, 32767);
        assert_eq!(state.left_trigger, 0);
    }

    #[test]
    fn pov_to_eight_way_dpad() {
        assert_eq!(pov_to_dpad_mask(-1), 0);
        assert_eq!(pov_to_dpad_mask(0), XboxButton::DpadUp.bitmask());
        assert_eq!(
            pov_to_dpad_mask(4500),
            XboxButton::DpadUp.bitmask() | XboxButton::DpadRight.bitmask()
        );
        assert_eq!(pov_to_dpad_mask(9000), XboxButton::DpadRight.bitmask());
        assert_eq!(
            pov_to_dpad_mask(13500),
            XboxButton::DpadDown.bitmask() | XboxButton::DpadRight.bitmask()
        );
        assert_eq!(pov_to_dpad_mask(18000), XboxButton::DpadDown.bitmask());
        assert_eq!(
            pov_to_dpad_mask(22500),
            XboxButton::DpadDown.bitmask() | XboxButton::DpadLeft.bitmask()
        );
        assert_eq!(pov_to_dpad_mask(27000), XboxButton::DpadLeft.bitmask());
        assert_eq!(
            pov_to_dpad_mask(31500),
            XboxButton::DpadUp.bitmask() | XboxButton::DpadLeft.bitmask()
        );
    }

    #[test]
    fn map_input_end_to_end() {
        let profile = MappingProfile::default_generic();
        let mut raw = RawInputState::default();
        raw.buttons[0] = true; // A
        raw.buttons[5] = true; // RB
        raw.buttons[7] = true; // RT
        raw.axes[RawAxisId::X.index()] = 32767;
        raw.axes[RawAxisId::Y.index()] = -32768; // inverted in default_generic -> +32767
        raw.povs[0] = 9000; // Right

        let mapped = map_input(&raw, &profile);
        assert!(mapped.is_pressed(XboxButton::A));
        assert!(mapped.is_pressed(XboxButton::RightShoulder));
        assert!(mapped.is_pressed(XboxButton::DpadRight));
        assert!(!mapped.is_pressed(XboxButton::B));
        assert_eq!(mapped.right_trigger, 255);
        assert_eq!(mapped.left_trigger, 0);
        assert_eq!(mapped.thumb_lx, 32767);
        assert_eq!(mapped.thumb_ly, 32767);
    }

    #[test]
    fn clear_source_and_axis_trigger_mapping_work() {
        let mut profile = MappingProfile::default_generic();
        profile.left_trigger = PhysicalSource::Axis {
            axis: RawAxisId::Z,
            invert: false,
        };
        profile.right_trigger = PhysicalSource::Axis {
            axis: RawAxisId::Rz,
            invert: true,
        };
        profile.clear_source(PhysicalSource::Button(0));
        assert_eq!(
            profile.buttons.get(&XboxButton::A),
            Some(&PhysicalSource::None)
        );

        let mut raw = RawInputState::default();
        raw.axes[RawAxisId::Z.index()] = 32767;
        raw.axes[RawAxisId::Rz.index()] = -32768;
        let mapped = map_input(&raw, &profile);
        assert_eq!(mapped.left_trigger, 255);
        assert_eq!(mapped.right_trigger, 255);
    }

    #[test]
    fn radial_deadzone_preserves_shallow_diagonal_angles_without_axial_snapping() {
        let cfg = StickConfig {
            deadzone: 0.10,
            anti_deadzone: 0.0,
            curve: 1.0,
            invert_x: false,
            invert_y: false,
        };
        // Inside circular deadzone -> (0, 0)
        assert_eq!(apply_stick_2d(2000, 2000, &cfg, false, false), (0, 0));

        // Shallow diagonal: X=50% (~16384), Y=6% (~1966 < 10% per-axis deadzone).
        // With old per-axis deadzone Y was snapped to 0; radial deadzone preserves the angle!
        let (x, y) = apply_stick_2d(16384, 1966, &cfg, false, false);
        assert!(x > 10_000, "expected strong X output, got {x}");
        assert!(
            y > 1_000,
            "expected preserved non-zero diagonal Y output, got {y}"
        );

        // Full diagonal corner still reaches full (32767, 32767)
        assert_eq!(
            apply_stick_2d(32767, 32767, &cfg, false, false),
            (32767, 32767)
        );
    }
}
