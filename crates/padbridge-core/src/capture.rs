use crate::mapping::PhysicalSource;
use crate::state::{RawAxisId, RawInputState};

pub const CAPTURE_AXIS_THRESHOLD: i32 = 12_000;
pub const NEUTRAL_AXIS_THRESHOLD: i32 = 6_000;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CaptureExpectation {
    /// Any button, POV, or axis deflection (default).
    Any,
    /// Expects positive output when pushed (e.g., Stick Right `+X` or Trigger pull).
    /// If physical axis moves negative (`delta < 0`), sets `invert: true`.
    PositiveAxis,
    /// Expects positive XInput `+Y` when stick is pushed UP.
    /// DirectInput `lY` normally moves negative (`delta < 0`) when pushed UP, so `delta < 0` sets `invert: true`.
    StickUpY,
}

pub fn detect_physical_input(
    baseline: &RawInputState,
    current: &RawInputState,
) -> Option<PhysicalSource> {
    detect_physical_input_for(baseline, current, CaptureExpectation::Any)
}

pub fn detect_physical_input_for(
    baseline: &RawInputState,
    current: &RawInputState,
    expectation: CaptureExpectation,
) -> Option<PhysicalSource> {
    for idx in 0..current.buttons.len() {
        if current.buttons[idx] && !baseline.buttons[idx] {
            return Some(PhysicalSource::Button(idx as u8));
        }
    }

    for idx in 0..current.povs.len() {
        if current.povs[idx] >= 0 && baseline.povs[idx] < 0 {
            return Some(PhysicalSource::Pov { index: idx as u8 });
        }
    }

    let mut best_axis: Option<(usize, i32)> = None;
    for (idx, (&cur, &base)) in current.axes.iter().zip(baseline.axes.iter()).enumerate() {
        let signed_delta = cur.saturating_sub(base);
        let mag = signed_delta.abs();
        if mag >= CAPTURE_AXIS_THRESHOLD
            && best_axis.is_none_or(|(_, best_delta)| mag > best_delta.abs())
        {
            best_axis = Some((idx, signed_delta));
        }
    }

    best_axis.map(|(idx, signed_delta)| {
        let invert = match expectation {
            CaptureExpectation::Any => false,
            CaptureExpectation::PositiveAxis | CaptureExpectation::StickUpY => signed_delta < 0,
        };
        PhysicalSource::Axis {
            axis: RawAxisId::ALL[idx],
            invert,
        }
    })
}

pub fn is_near_neutral(baseline: &RawInputState, current: &RawInputState) -> bool {
    if current.buttons.iter().any(|&b| b) {
        return false;
    }
    if current.povs.iter().any(|&p| p >= 0) {
        return false;
    }
    current
        .axes
        .iter()
        .zip(baseline.axes.iter())
        .all(|(&c, &b)| c.saturating_sub(b).abs() <= NEUTRAL_AXIS_THRESHOLD)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_held_button_and_detects_new_press() {
        let mut baseline = RawInputState::default();
        baseline.buttons[2] = true;

        let mut current = baseline.clone();
        assert_eq!(detect_physical_input(&baseline, &current), None);

        current.buttons[5] = true;
        assert_eq!(
            detect_physical_input(&baseline, &current),
            Some(PhysicalSource::Button(5))
        );
    }

    #[test]
    fn detects_axis_deflection_beyond_threshold_and_direction() {
        let mut baseline = RawInputState::default();
        baseline.axes[RawAxisId::X.index()] = 2000;

        let mut current = baseline.clone();
        current.axes[RawAxisId::X.index()] = 6000;
        assert_eq!(detect_physical_input(&baseline, &current), None);

        current.axes[RawAxisId::Rx.index()] = -20_000;
        assert_eq!(
            detect_physical_input(&baseline, &current),
            Some(PhysicalSource::Axis {
                axis: RawAxisId::Rx,
                invert: false
            })
        );
        assert_eq!(
            detect_physical_input_for(&baseline, &current, CaptureExpectation::StickUpY),
            Some(PhysicalSource::Axis {
                axis: RawAxisId::Rx,
                invert: true
            })
        );
        assert!(!is_near_neutral(&baseline, &current));
        assert!(is_near_neutral(&baseline, &baseline));
    }

    #[test]
    fn detects_pov_hat_activation() {
        let baseline = RawInputState::default();
        let mut current = baseline.clone();
        current.povs[0] = 9000;
        assert_eq!(
            detect_physical_input(&baseline, &current),
            Some(PhysicalSource::Pov { index: 0 })
        );
    }
}
