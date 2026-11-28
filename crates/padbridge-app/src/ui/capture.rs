use padbridge_core::mapping::{MappingProfile, PhysicalSource};
use padbridge_core::state::{RawAxisId, RawInputState, XboxButton};

use crate::ui::state::{AppState, CaptureSession, MappingTarget, StickParam, WizardSession};

const AXIS_CAPTURE_THRESHOLD: i32 = 11_000;
const AXIS_RELEASE_THRESHOLD: i32 = 6_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureOutcome {
    Idle,
    Updated(String),
    WizardFinished,
}

pub fn start_single_capture(state: &mut AppState, target: MappingTarget) {
    state.wizard = None;
    state.capture = Some(CaptureSession {
        target,
        baseline: state.raw_state.clone(),
        waiting_for_release: has_active_input(&state.raw_state, &RawInputState::default()),
    });
    state.status_message = format!("Action needed: {}...", target.prompt_hint());
}

pub fn start_wizard(state: &mut AppState) {
    state.capture = None;
    let first = MappingTarget::WIZARD_ORDER[0];
    state.wizard = Some(WizardSession {
        step: 0,
        capture: CaptureSession {
            target: first,
            baseline: state.raw_state.clone(),
            waiting_for_release: has_active_input(&state.raw_state, &RawInputState::default()),
        },
    });
    state.status_message = format!(
        "Guided Calibrate (1/{}): {}",
        MappingTarget::WIZARD_ORDER.len(),
        first.prompt_hint()
    );
}

pub fn skip_wizard_step(state: &mut AppState) -> bool {
    let Some(mut wiz) = state.wizard.take() else {
        return false;
    };
    wiz.step += 1;
    if wiz.step >= MappingTarget::WIZARD_ORDER.len() {
        state.status_message = "Guided Calibration complete!".to_string();
        return true;
    }
    let next = MappingTarget::WIZARD_ORDER[wiz.step];
    wiz.capture = CaptureSession {
        target: next,
        baseline: state.raw_state.clone(),
        waiting_for_release: true,
    };
    state.status_message = format!(
        "Skipped -> Step {}/{}: {}",
        wiz.step + 1,
        MappingTarget::WIZARD_ORDER.len(),
        next.prompt_hint()
    );
    state.wizard = Some(wiz);
    false
}

pub fn finish_wizard(state: &mut AppState) {
    state.wizard = None;
    state.capture = None;
    state.status_message = "Guided Calibration finished and saved.".to_string();
}

pub fn cancel_capture(state: &mut AppState) {
    state.capture = None;
    state.wizard = None;
    state.status_message = "Capture cancelled.".to_string();
}

pub fn poll_capture(state: &mut AppState, raw: &RawInputState) -> CaptureOutcome {
    if let Some(mut wiz) = state.wizard.take() {
        if wiz.capture.waiting_for_release {
            if !has_active_input(raw, &wiz.capture.baseline) {
                wiz.capture.baseline = raw.clone();
                wiz.capture.waiting_for_release = false;
            }
            state.wizard = Some(wiz);
            return CaptureOutcome::Idle;
        }
        if let Some(src) = detect_physical_source(raw, &wiz.capture.baseline, wiz.capture.target) {
            let target = wiz.capture.target;
            apply_binding(&mut state.profile, target, src);
            state.profile_dirty = true;
            let bound_desc = format!("Mapped {} -> {}", target.label(), src.describe());
            wiz.step += 1;
            if wiz.step >= MappingTarget::WIZARD_ORDER.len() {
                state.status_message = format!("{bound_desc} · Guided Calibration complete!");
                return CaptureOutcome::WizardFinished;
            }
            let next = MappingTarget::WIZARD_ORDER[wiz.step];
            let next_step_num = wiz.step + 1;
            wiz.capture = CaptureSession {
                target: next,
                baseline: raw.clone(),
                waiting_for_release: true,
            };
            state.wizard = Some(wiz);
            state.status_message = format!(
                "{bound_desc} · Next ({next_step_num}/{}): {}",
                MappingTarget::WIZARD_ORDER.len(),
                next.prompt_hint()
            );
            return CaptureOutcome::Updated(bound_desc);
        }
        state.wizard = Some(wiz);
        return CaptureOutcome::Idle;
    }

    if let Some(mut cap) = state.capture.take() {
        if cap.waiting_for_release {
            if !has_active_input(raw, &cap.baseline) {
                cap.baseline = raw.clone();
                cap.waiting_for_release = false;
            }
            state.capture = Some(cap);
            return CaptureOutcome::Idle;
        }
        if let Some(src) = detect_physical_source(raw, &cap.baseline, cap.target) {
            apply_binding(&mut state.profile, cap.target, src);
            state.profile_dirty = true;
            let msg = format!("Mapped {} -> {}", cap.target.label(), src.describe());
            state.status_message = msg.clone();
            return CaptureOutcome::Updated(msg);
        }
        state.capture = Some(cap);
    }

    CaptureOutcome::Idle
}

pub fn apply_binding(profile: &mut MappingProfile, target: MappingTarget, src: PhysicalSource) {
    match target {
        MappingTarget::ButtonA => {
            profile.buttons.insert(XboxButton::A, src);
        }
        MappingTarget::ButtonB => {
            profile.buttons.insert(XboxButton::B, src);
        }
        MappingTarget::ButtonX => {
            profile.buttons.insert(XboxButton::X, src);
        }
        MappingTarget::ButtonY => {
            profile.buttons.insert(XboxButton::Y, src);
        }
        MappingTarget::LeftBumper => {
            profile.buttons.insert(XboxButton::LeftShoulder, src);
        }
        MappingTarget::RightBumper => {
            profile.buttons.insert(XboxButton::RightShoulder, src);
        }
        MappingTarget::Back => {
            profile.buttons.insert(XboxButton::Back, src);
        }
        MappingTarget::Start => {
            profile.buttons.insert(XboxButton::Start, src);
        }
        MappingTarget::Guide => {
            profile.buttons.insert(XboxButton::Guide, src);
        }
        MappingTarget::LeftThumb => {
            profile.buttons.insert(XboxButton::LeftThumb, src);
        }
        MappingTarget::RightThumb => {
            profile.buttons.insert(XboxButton::RightThumb, src);
        }
        MappingTarget::DpadUp
        | MappingTarget::DpadDown
        | MappingTarget::DpadLeft
        | MappingTarget::DpadRight => {
            if let PhysicalSource::Pov { index } = src {
                profile.dpad_pov = Some(index);
                for b in [
                    XboxButton::DpadUp,
                    XboxButton::DpadDown,
                    XboxButton::DpadLeft,
                    XboxButton::DpadRight,
                ] {
                    profile.buttons.remove(&b);
                }
            } else {
                let btn = match target {
                    MappingTarget::DpadUp => XboxButton::DpadUp,
                    MappingTarget::DpadDown => XboxButton::DpadDown,
                    MappingTarget::DpadLeft => XboxButton::DpadLeft,
                    _ => XboxButton::DpadRight,
                };
                profile.buttons.insert(btn, src);
            }
        }
        MappingTarget::LeftTrigger => profile.left_trigger = src,
        MappingTarget::RightTrigger => profile.right_trigger = src,
        MappingTarget::LeftStickX
        | MappingTarget::LeftStickLeft
        | MappingTarget::LeftStickRight => {
            profile.left_x = src;
            profile.left_stick.invert_x = false;
        }
        MappingTarget::LeftStickY | MappingTarget::LeftStickUp | MappingTarget::LeftStickDown => {
            profile.left_y = src;
            profile.left_stick.invert_y = false;
        }
        MappingTarget::RightStickX
        | MappingTarget::RightStickLeft
        | MappingTarget::RightStickRight => {
            profile.right_x = src;
            profile.right_stick.invert_x = false;
        }
        MappingTarget::RightStickY
        | MappingTarget::RightStickUp
        | MappingTarget::RightStickDown => {
            profile.right_y = src;
            profile.right_stick.invert_y = false;
        }
    }
}

pub fn adjust_stick(profile: &mut MappingProfile, left: bool, param: StickParam, delta: i32) {
    let cfg = if left {
        &mut profile.left_stick
    } else {
        &mut profile.right_stick
    };
    match param {
        StickParam::Deadzone => {
            cfg.deadzone = (cfg.deadzone + delta as f32 * 0.02).clamp(0.0, 0.45);
        }
        StickParam::AntiDeadzone => {
            cfg.anti_deadzone = (cfg.anti_deadzone + delta as f32 * 0.02).clamp(0.0, 0.40);
        }
        StickParam::Exponent => {
            cfg.curve = (cfg.curve + delta as f32 * 0.1).clamp(0.5, 3.0);
        }
        StickParam::InvertX => cfg.invert_x = !cfg.invert_x,
        StickParam::InvertY => cfg.invert_y = !cfg.invert_y,
    }
}

fn has_active_input(raw: &RawInputState, baseline: &RawInputState) -> bool {
    if raw.buttons.iter().any(|&b| b) {
        return true;
    }
    if raw.povs.iter().any(|&p| p >= 0) {
        return true;
    }
    raw.axes
        .iter()
        .zip(baseline.axes.iter())
        .any(|(&cur, &base)| (cur - base).abs() > AXIS_RELEASE_THRESHOLD)
}

fn detect_physical_source(
    raw: &RawInputState,
    baseline: &RawInputState,
    target: MappingTarget,
) -> Option<PhysicalSource> {
    if !target.is_axis_target() {
        if let Some((idx, _)) = raw
            .buttons
            .iter()
            .enumerate()
            .find(|&(i, &pressed)| pressed && !baseline.buttons[i])
        {
            return Some(PhysicalSource::Button(idx as u8));
        }
        if matches!(
            target,
            MappingTarget::DpadUp
                | MappingTarget::DpadDown
                | MappingTarget::DpadLeft
                | MappingTarget::DpadRight
        ) && let Some((idx, _)) = raw.povs.iter().enumerate().find(|&(_, &v)| v >= 0)
        {
            return Some(PhysicalSource::Pov { index: idx as u8 });
        }
    }

    if target.is_axis_target() || target.is_trigger_target() {
        let mut best: Option<(usize, i32)> = None;
        for (i, (&cur, &base)) in raw.axes.iter().zip(baseline.axes.iter()).enumerate() {
            let diff = cur - base;
            if diff.abs() > AXIS_CAPTURE_THRESHOLD
                && best.is_none_or(|(_, best_diff)| diff.abs() > best_diff.abs())
            {
                best = Some((i, diff));
            }
        }
        if let Some((axis_idx, diff)) = best
            && let Some(axis) = axis_from_index(axis_idx)
        {
            let want_positive = target.expected_positive_xinput();
            let raw_is_positive = diff > 0;
            let invert = raw_is_positive != want_positive;
            return Some(PhysicalSource::Axis { axis, invert });
        }
    }
    None
}

fn axis_from_index(idx: usize) -> Option<RawAxisId> {
    match idx {
        0 => Some(RawAxisId::X),
        1 => Some(RawAxisId::Y),
        2 => Some(RawAxisId::Z),
        3 => Some(RawAxisId::Rx),
        4 => Some(RawAxisId::Ry),
        5 => Some(RawAxisId::Rz),
        6 => Some(RawAxisId::Slider0),
        7 => Some(RawAxisId::Slider1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use padbridge_core::mapping::map_input;

    #[test]
    fn button_capture_binds_target_cleanly() {
        let mut state = AppState::new("profiles".into(), "padbridge.log".into());
        start_single_capture(&mut state, MappingTarget::ButtonX);
        let mut raw = RawInputState::default();
        raw.buttons[3] = true;
        let out = poll_capture(&mut state, &raw);
        assert!(matches!(out, CaptureOutcome::Updated(_)));
        assert_eq!(
            state.profile.buttons.get(&XboxButton::X),
            Some(&PhysicalSource::Button(3))
        );
    }

    #[test]
    fn directional_stick_calibration_never_inverts_standard_dinput_axes() {
        let mut state = AppState::new("profiles".into(), "padbridge.log".into());
        // Simulate a stale inverted setting before recalibrating
        state.profile.left_stick.invert_x = true;
        state.profile.left_stick.invert_y = true;

        // Standard DirectInput Left Stick: X Left = -32768, Right = +32767; Y Up = -32768, Down = +32767
        // 1. Calibrate Left Stick LEFT (user pushes stick LEFT -> raw X = -32768)
        start_single_capture(&mut state, MappingTarget::LeftStickLeft);
        let mut raw_left = RawInputState::default();
        raw_left.axes[0] = -32768;
        assert!(matches!(
            poll_capture(&mut state, &raw_left),
            CaptureOutcome::Updated(_)
        ));
        assert_eq!(map_input(&raw_left, &state.profile).thumb_lx, -32768);

        // 2. Calibrate Left Stick RIGHT (user pushes stick RIGHT -> raw X = +32767)
        start_single_capture(&mut state, MappingTarget::LeftStickRight);
        let mut raw_right = RawInputState::default();
        raw_right.axes[0] = 32767;
        assert!(matches!(
            poll_capture(&mut state, &raw_right),
            CaptureOutcome::Updated(_)
        ));
        assert_eq!(map_input(&raw_right, &state.profile).thumb_lx, 32767);
        assert_eq!(map_input(&raw_left, &state.profile).thumb_lx, -32768);

        // 3. Calibrate Left Stick UP (user pushes stick UP -> raw Y = -32768)
        start_single_capture(&mut state, MappingTarget::LeftStickUp);
        let mut raw_up = RawInputState::default();
        raw_up.axes[1] = -32768;
        assert!(matches!(
            poll_capture(&mut state, &raw_up),
            CaptureOutcome::Updated(_)
        ));
        assert_eq!(map_input(&raw_up, &state.profile).thumb_ly, 32767);

        // 4. Calibrate Left Stick DOWN (user pushes stick DOWN -> raw Y = +32767)
        start_single_capture(&mut state, MappingTarget::LeftStickDown);
        let mut raw_down = RawInputState::default();
        raw_down.axes[1] = 32767;
        assert!(matches!(
            poll_capture(&mut state, &raw_down),
            CaptureOutcome::Updated(_)
        ));
        assert_eq!(map_input(&raw_down, &state.profile).thumb_ly, -32768);
        assert_eq!(map_input(&raw_up, &state.profile).thumb_ly, 32767);
    }

    #[test]
    fn directional_stick_calibration_auto_corrects_reversed_hardware_axes() {
        let mut state = AppState::new("profiles".into(), "padbridge.log".into());
        // Hardware with reversed X (Left = +32767) and reversed Y (Up = +32767)
        start_single_capture(&mut state, MappingTarget::LeftStickLeft);
        let mut raw_left = RawInputState::default();
        raw_left.axes[0] = 32767;
        assert!(matches!(
            poll_capture(&mut state, &raw_left),
            CaptureOutcome::Updated(_)
        ));
        assert_eq!(map_input(&raw_left, &state.profile).thumb_lx, -32768);

        start_single_capture(&mut state, MappingTarget::LeftStickUp);
        let mut raw_up = RawInputState::default();
        raw_up.axes[1] = 32767;
        assert!(matches!(
            poll_capture(&mut state, &raw_up),
            CaptureOutcome::Updated(_)
        ));
        assert_eq!(map_input(&raw_up, &state.profile).thumb_ly, 32767);
    }
}
