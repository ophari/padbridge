use crate::mapping::PhysicalSource;
use crate::state::{RawAxisId, RawInputState};

pub const CAPTURE_AXIS_THRESHOLD: i32 = 14_000;

pub fn detect_physical_input(
    baseline: &RawInputState,
    current: &RawInputState,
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
        let delta = cur.saturating_sub(base).abs();
        if delta >= CAPTURE_AXIS_THRESHOLD
            && best_axis.is_none_or(|(_, best_delta)| delta > best_delta)
        {
            best_axis = Some((idx, delta));
        }
    }

    best_axis.map(|(idx, _)| PhysicalSource::Axis {
        axis: RawAxisId::ALL[idx],
        invert: false,
    })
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
    fn detects_axis_deflection_beyond_threshold() {
        let mut baseline = RawInputState::default();
        baseline.axes[RawAxisId::X.index()] = 2000;

        let mut current = baseline.clone();
        current.axes[RawAxisId::X.index()] = 8000;
        assert_eq!(detect_physical_input(&baseline, &current), None);

        current.axes[RawAxisId::Rx.index()] = -20_000;
        assert_eq!(
            detect_physical_input(&baseline, &current),
            Some(PhysicalSource::Axis {
                axis: RawAxisId::Rx,
                invert: false
            })
        );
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
