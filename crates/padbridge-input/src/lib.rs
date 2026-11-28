#![forbid(unsafe_code)]

use std::time::Duration;

use padbridge_core::calibration::DeviceCalibration;
use padbridge_core::state::{DeviceInfo, DeviceStatus, RawInputState};
use padbridge_ffi::{
    DISCL_BACKGROUND, DISCL_FOREGROUND, DISCL_NONEXCLUSIVE, DeviceGuid, DirectInput8,
    DirectInputDevice, DirectInputEffect, EnumeratedDevice, WindowHandle, is_dinput8_available,
};

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum PollRate {
    Hz125,
    #[default]
    Hz250,
    Hz500,
    Hz1000,
}

impl PollRate {
    pub const fn hz(self) -> u16 {
        match self {
            PollRate::Hz125 => 125,
            PollRate::Hz250 => 250,
            PollRate::Hz500 => 500,
            PollRate::Hz1000 => 1000,
        }
    }

    pub const fn interval(self) -> Duration {
        match self {
            PollRate::Hz125 => Duration::from_millis(8),
            PollRate::Hz250 => Duration::from_millis(4),
            PollRate::Hz500 => Duration::from_millis(2),
            PollRate::Hz1000 => Duration::from_millis(1),
        }
    }

    pub const fn next(self) -> Self {
        match self {
            PollRate::Hz125 => PollRate::Hz250,
            PollRate::Hz250 => PollRate::Hz500,
            PollRate::Hz500 => PollRate::Hz1000,
            PollRate::Hz1000 => PollRate::Hz125,
        }
    }
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct HotplugSummary {
    pub added: usize,
    pub reconnected: usize,
    pub disconnected: usize,
    pub total_connected: usize,
}

impl HotplugSummary {
    pub const fn changed(&self) -> bool {
        self.added > 0 || self.reconnected > 0 || self.disconnected > 0
    }
}

struct ManagedDevice {
    instance_guid: DeviceGuid,
    info: DeviceInfo,
    // Drop `ff_effect` BEFORE `device` so COM effect is released while device is still valid.
    ff_effect: Option<DirectInputEffect>,
    device: Option<DirectInputDevice>,
    calibration: DeviceCalibration,
    last_raw_uncalibrated: RawInputState,
    last_state: RawInputState,
}

pub struct DirectInputManager {
    // Drop `slots` (`IDirectInputDevice8W`) BEFORE `di` (`IDirectInput8W`)!
    slots: Vec<ManagedDevice>,
    di: Option<DirectInput8>,
    init_error: Option<String>,
    dinput8_available: bool,
    poll_rate: PollRate,
}

impl Default for DirectInputManager {
    fn default() -> Self {
        Self::new()
    }
}

impl DirectInputManager {
    pub fn new() -> Self {
        let dinput8_available = is_dinput8_available();
        let (di, init_error) = match DirectInput8::new() {
            Ok(instance) => (Some(instance), None),
            Err(err) => (None, Some(err.to_string())),
        };

        Self {
            di,
            init_error,
            dinput8_available,
            slots: Vec::new(),
            poll_rate: PollRate::default(),
        }
    }

    pub const fn is_dinput8_available(&self) -> bool {
        self.dinput8_available
    }

    pub fn init_error(&self) -> Option<&str> {
        self.init_error.as_deref()
    }

    pub const fn poll_rate(&self) -> PollRate {
        self.poll_rate
    }

    pub fn set_poll_rate(&mut self, rate: PollRate) {
        self.poll_rate = rate;
    }

    pub fn devices(&self) -> Vec<DeviceInfo> {
        self.slots.iter().map(|s| s.info.clone()).collect()
    }

    pub fn device_info(&self, index: usize) -> Option<&DeviceInfo> {
        self.slots.get(index).map(|s| &s.info)
    }

    pub fn refresh_devices(
        &mut self,
        window: Option<&WindowHandle>,
    ) -> Result<HotplugSummary, String> {
        let Some(di) = self.di.as_ref() else {
            return Err(self
                .init_error
                .clone()
                .unwrap_or_else(|| "DirectInput8 is not initialized".to_string()));
        };

        let enumerated = di.enum_game_controllers_fast().map_err(|e| e.to_string())?;
        let mut summary = HotplugSummary::default();
        let mut seen = vec![false; self.slots.len()];

        for dev in enumerated {
            if let Some((slot_idx, slot)) = self
                .slots
                .iter_mut()
                .enumerate()
                .find(|(_, s)| s.instance_guid == dev.instance_guid)
            {
                seen[slot_idx] = true;
                slot.info.name = clean_device_name(&dev);

                if slot.info.status == DeviceStatus::Disconnected || slot.device.is_none() {
                    let (opened, new_cal, caps) = open_and_configure(di, &dev, window);
                    if let Some((buttons, axes, povs, supports_ff)) = caps {
                        slot.info.button_count = buttons;
                        slot.info.axis_count = axes;
                        slot.info.pov_count = povs;
                        slot.info.supports_ff = supports_ff;
                    }
                    if let Some(cal) = new_cal {
                        // Preserve user-captured centers when reconnecting the same device.
                        for (dst, src) in slot.calibration.axes.iter_mut().zip(cal.axes.iter()) {
                            dst.min = src.min;
                            dst.max = src.max;
                        }
                    }
                    slot.ff_effect = None;
                    slot.device = opened;
                    if slot.info.status == DeviceStatus::Disconnected {
                        slot.info.status = DeviceStatus::Connected;
                        summary.reconnected += 1;
                    }
                }
            } else {
                let (opened, cal, caps) = open_and_configure(di, &dev, window);
                let (button_count, axis_count, pov_count, supports_ff) = caps.unwrap_or((
                    dev.button_count,
                    dev.axis_count,
                    dev.pov_count,
                    dev.supports_ff,
                ));
                let info = DeviceInfo {
                    id: format!("dinput-{}", self.slots.len() + 1),
                    name: clean_device_name(&dev),
                    vid: dev.vid,
                    pid: dev.pid,
                    guid: dev.instance_guid.to_guid_string(),
                    button_count,
                    axis_count,
                    pov_count,
                    supports_ff,
                    status: DeviceStatus::Connected,
                };
                self.slots.push(ManagedDevice {
                    instance_guid: dev.instance_guid,
                    info,
                    device: opened,
                    ff_effect: None,
                    calibration: cal.unwrap_or_default(),
                    last_raw_uncalibrated: RawInputState::default(),
                    last_state: RawInputState::default(),
                });
                seen.push(true);
                summary.added += 1;
            }
        }

        for (slot_idx, was_seen) in seen.into_iter().enumerate() {
            if !was_seen {
                let slot = &mut self.slots[slot_idx];
                if slot.info.status == DeviceStatus::Connected {
                    slot.info.status = DeviceStatus::Disconnected;
                    slot.ff_effect = None;
                    slot.device = None;
                    slot.last_state = RawInputState::default();
                    summary.disconnected += 1;
                }
            }
        }

        summary.total_connected = self
            .slots
            .iter()
            .filter(|s| s.info.status == DeviceStatus::Connected)
            .count();

        Ok(summary)
    }

    pub fn poll_device(&mut self, index: usize, window: Option<&WindowHandle>) -> RawInputState {
        let Some(slot) = self.slots.get_mut(index) else {
            return RawInputState::default();
        };
        if slot.info.status == DeviceStatus::Disconnected {
            return RawInputState::default();
        }

        if slot.device.is_none()
            && let Some(di) = self.di.as_ref()
            && let Ok(dev) = di.open_device(slot.instance_guid)
        {
            configure_device_handle(&dev, window);
            slot.device = Some(dev);
        }

        let Some(handle) = slot.device.as_ref() else {
            return RawInputState::default();
        };

        match handle.poll_state() {
            Ok(joy) => {
                let raw = RawInputState {
                    axes: joy.axes,
                    buttons: joy.buttons,
                    povs: [joy.povs[0], joy.povs[1]],
                };
                slot.last_raw_uncalibrated = raw.clone();
                let mut calibrated = raw;
                slot.calibration.apply(&mut calibrated);
                slot.last_state = calibrated.clone();
                calibrated
            }
            Err(err) if err.is_unplugged() => {
                slot.info.status = DeviceStatus::Disconnected;
                slot.ff_effect = None;
                slot.device = None;
                slot.last_state = RawInputState::default();
                RawInputState::default()
            }
            Err(err) if err.is_focus_lost() => {
                // Keep device marked Connected when app window is unfocused (DISCL_FOREGROUND).
                slot.last_state.clone()
            }
            Err(_) => slot.last_state.clone(),
        }
    }

    pub fn calibrate_center(&mut self, index: usize) -> bool {
        let Some(slot) = self.slots.get_mut(index) else {
            return false;
        };
        slot.calibration.capture_center(&slot.last_raw_uncalibrated);
        let mut calibrated = slot.last_raw_uncalibrated.clone();
        slot.calibration.apply(&mut calibrated);
        slot.last_state = calibrated;
        true
    }

    pub fn reset_calibration(&mut self, index: usize) -> bool {
        let Some(slot) = self.slots.get_mut(index) else {
            return false;
        };
        slot.calibration = DeviceCalibration::default();
        true
    }

    pub fn calibration(&self, index: usize) -> Option<DeviceCalibration> {
        self.slots.get(index).map(|s| s.calibration)
    }

    pub fn set_calibration(&mut self, index: usize, cal: DeviceCalibration) -> bool {
        let Some(slot) = self.slots.get_mut(index) else {
            return false;
        };
        slot.calibration = cal;
        true
    }

    pub fn set_rumble(&mut self, index: usize, left: u16, right: u16) -> bool {
        let Some(slot) = self.slots.get_mut(index) else {
            return false;
        };
        if slot.info.status == DeviceStatus::Disconnected || !slot.info.supports_ff {
            return false;
        }
        let Some(dev) = slot.device.as_ref() else {
            return false;
        };
        if slot.ff_effect.is_none() {
            match dev.create_rumble_effect() {
                Ok(effect) => slot.ff_effect = Some(effect),
                Err(_) => return false,
            }
        }
        let Some(effect) = slot.ff_effect.as_ref() else {
            return false;
        };
        match effect.set_intensity(left, right) {
            Ok(()) => true,
            Err(err) if err.is_focus_lost() => {
                let _ = dev.acquire();
                effect.set_intensity(left, right).is_ok()
            }
            Err(_) => false,
        }
    }
}

fn clean_device_name(dev: &EnumeratedDevice) -> String {
    let trimmed = dev.instance_name.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    let prod = dev.product_name.trim();
    if !prod.is_empty() {
        return prod.to_string();
    }
    format!("DirectInput Device ({:04X}:{:04X})", dev.vid, dev.pid)
}

fn configure_device_handle(
    dev: &DirectInputDevice,
    window: Option<&WindowHandle>,
) -> Option<DeviceCalibration> {
    // Non-exclusive background keeps input flowing during calibration, dialogs, and fullscreen games;
    // falls back to foreground non-exclusive if the driver requires an HWND.
    if dev
        .set_cooperative_level(None, DISCL_NONEXCLUSIVE | DISCL_BACKGROUND)
        .is_err()
        && let Some(win) = window
    {
        let _ = dev.set_cooperative_level(Some(win), DISCL_NONEXCLUSIVE | DISCL_FOREGROUND);
    }
    let _ = dev.set_deadzone(0);
    let cal = if dev.set_axis_range(-32768, 32767).is_ok() {
        DeviceCalibration::default()
    } else if let Ok((min, max)) = dev.get_axis_range() {
        DeviceCalibration::from_uniform_range(min, max)
    } else {
        DeviceCalibration::default()
    };
    let _ = dev.acquire();
    Some(cal)
}

type DeviceCapsTuple = (u8, u8, u8, bool);

fn open_and_configure(
    di: &DirectInput8,
    dev: &EnumeratedDevice,
    window: Option<&WindowHandle>,
) -> (
    Option<DirectInputDevice>,
    Option<DeviceCalibration>,
    Option<DeviceCapsTuple>,
) {
    match di.open_device(dev.instance_guid) {
        Ok(handle) => {
            let caps = handle.capabilities().ok().map(|c| {
                (
                    c.buttons.min(u8::MAX as u32) as u8,
                    c.axes.min(u8::MAX as u32) as u8,
                    c.povs.min(u8::MAX as u32) as u8,
                    c.supports_ff,
                )
            });
            let mut cal = configure_device_handle(&handle, window);
            // Auto-center stick axes on first connect (B5) assuming controller starts at rest.
            if let Some(ref mut device_cal) = cal
                && let Ok(joy) = handle.poll_state()
            {
                let initial = RawInputState {
                    axes: joy.axes,
                    buttons: joy.buttons,
                    povs: [joy.povs[0], joy.povs[1]],
                };
                device_cal.capture_center(&initial);
            }
            (Some(handle), cal, caps)
        }
        Err(_) => (None, None, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poll_rate_intervals_match_spec() {
        assert_eq!(PollRate::Hz125.hz(), 125);
        assert_eq!(PollRate::Hz125.interval(), Duration::from_millis(8));
        assert_eq!(PollRate::Hz250.hz(), 250);
        assert_eq!(PollRate::Hz250.interval(), Duration::from_millis(4));
        assert_eq!(PollRate::Hz500.hz(), 500);
        assert_eq!(PollRate::Hz500.interval(), Duration::from_millis(2));
        assert_eq!(PollRate::Hz1000.hz(), 1000);
        assert_eq!(PollRate::Hz1000.interval(), Duration::from_millis(1));
        assert_eq!(PollRate::Hz250.next(), PollRate::Hz500);
    }

    #[test]
    fn live_directinput_manager_enumerates_and_polls() {
        let mut mgr = DirectInputManager::new();
        assert!(mgr.is_dinput8_available());
        let summary = mgr
            .refresh_devices(None)
            .expect("refresh_devices should succeed");
        let devices = mgr.devices();
        assert_eq!(devices.len(), summary.total_connected);

        if !devices.is_empty() {
            let state = mgr.poll_device(0, None);
            println!(
                "Polled [0] '{}' -> axes={:?}, pov0={}, btn0={}",
                devices[0].name,
                &state.axes[..4],
                state.povs[0],
                state.buttons[0]
            );
            let ff_result = mgr.set_rumble(0, 32_000, 16_000);
            if !devices[0].supports_ff {
                assert!(!ff_result);
            }
            let _ = mgr.set_rumble(0, 0, 0);
        }
        assert!(!mgr.set_rumble(99, 10_000, 10_000));
    }
}
