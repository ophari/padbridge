use crate::state::RawInputState;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct AxisCalibration {
    pub min: i32,
    pub center: i32,
    pub max: i32,
}

impl Default for AxisCalibration {
    fn default() -> Self {
        Self {
            min: -32768,
            center: 0,
            max: 32767,
        }
    }
}

impl AxisCalibration {
    pub const fn from_range(min: i32, max: i32) -> Self {
        if min >= max {
            return Self {
                min: -32768,
                center: 0,
                max: 32767,
            };
        }
        let span = (max as i64) - (min as i64);
        let center = (min as i64 + span / 2) as i32;
        Self { min, center, max }
    }

    pub fn calibrate(&self, raw: i32) -> i32 {
        if self.min >= self.max {
            return raw.clamp(-32768, 32767);
        }

        let clamped = raw.clamp(self.min, self.max);
        if clamped == self.center {
            return 0;
        }

        if clamped > self.center {
            let span = (self.max as i64 - self.center as i64).max(1);
            let num = (clamped as i64 - self.center as i64) * 32767;
            ((num + span / 2) / span).clamp(0, 32767) as i32
        } else {
            let span = (self.center as i64 - self.min as i64).max(1);
            let num = (self.center as i64 - clamped as i64) * 32768;
            (-((num + span / 2) / span)).clamp(-32768, 0) as i32
        }
    }
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceCalibration {
    pub axes: [AxisCalibration; 8],
}

impl DeviceCalibration {
    pub const fn from_uniform_range(min: i32, max: i32) -> Self {
        Self {
            axes: [AxisCalibration::from_range(min, max); 8],
        }
    }

    pub fn apply(&self, raw: &mut RawInputState) {
        for (val, cal) in raw.axes.iter_mut().zip(self.axes.iter()) {
            *val = cal.calibrate(*val);
        }
    }

    pub fn capture_center(&mut self, raw: &RawInputState) {
        for (cal, &sample) in self.axes.iter_mut().zip(raw.axes.iter()) {
            if cal.max - cal.min >= 2 {
                cal.center = sample.clamp(cal.min + 1, cal.max - 1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_range_preserves_endpoints_and_zero() {
        let cal = AxisCalibration::default();
        assert_eq!(cal.calibrate(-32768), -32768);
        assert_eq!(cal.calibrate(0), 0);
        assert_eq!(cal.calibrate(32767), 32767);
    }

    #[test]
    fn unsigned_hid_range_maps_to_signed_xinput_range() {
        let cal = AxisCalibration::from_range(0, 65535);
        assert_eq!(cal.calibrate(0), -32768);
        assert!((cal.calibrate(32767)..=cal.calibrate(32768)).contains(&0));
        assert_eq!(cal.calibrate(65535), 32767);
    }

    #[test]
    fn shifted_center_straightens_axis() {
        let cal = AxisCalibration {
            min: -32768,
            center: 4000,
            max: 32767,
        };
        assert_eq!(cal.calibrate(4000), 0);
        assert_eq!(cal.calibrate(32767), 32767);
        assert_eq!(cal.calibrate(-32768), -32768);
    }

    #[test]
    fn capture_center_zeros_drifted_sample() {
        let mut dev_cal = DeviceCalibration::default();
        let mut raw = RawInputState::default();
        raw.axes[0] = 2400;
        raw.axes[1] = -1800;

        dev_cal.capture_center(&raw);
        dev_cal.apply(&mut raw);
        assert_eq!(raw.axes[0], 0);
        assert_eq!(raw.axes[1], 0);
    }
}
