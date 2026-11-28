mod dinput8;
mod dinput_com;
mod dinput_consts;
mod dinput_data_format;
mod dinput_device;
mod dinput_effect;
mod dinput_types;

pub use dinput_consts::*;
pub use dinput_device::DirectInputDevice;
pub use dinput_effect::{DirectInputEffect, scale_rumble_to_gain};
pub use dinput_types::*;
pub use dinput8::{DirectInput8, is_dinput8_available};

#[cfg(test)]
mod tests {
    use core::mem::size_of;
    use std::time::Instant;

    use super::*;

    #[test]
    fn directinput_struct_sizes_match_sdk_abi() {
        assert_eq!(size_of::<DIJOYSTATE2>(), 272);
        assert_eq!(size_of::<DIDEVICEINSTANCEW>(), 1100);
        assert_eq!(size_of::<DIDEVICEOBJECTINSTANCEW>(), 576);
        assert_eq!(size_of::<DIDEVCAPS>(), 44);
        assert_eq!(size_of::<DIPROPHEADER>(), 16);
        assert_eq!(size_of::<DIPROPDWORD>(), 20);
        assert_eq!(size_of::<DIPROPRANGE>(), 24);
        assert_eq!(size_of::<DICONSTANTFORCE>(), 4);
        assert_eq!(size_of::<DIPERIODIC>(), 16);
        assert_eq!(size_of::<DIENVELOPE>(), 20);

        #[cfg(target_pointer_width = "64")]
        {
            assert_eq!(size_of::<DIOBJECTDATAFORMAT>(), 24);
            assert_eq!(size_of::<DIDATAFORMAT>(), 32);
            assert_eq!(size_of::<DIEFFECT>(), 80);
        }
    }

    #[test]
    fn guid_formatting_and_vid_pid_extraction() {
        let guid = DeviceGuid::from_raw_parts(
            0x0006_0079,
            0x0000,
            0x0000,
            [0x00, 0x00, 0x50, 0x49, 0x44, 0x56, 0x49, 0x44],
        );
        assert_eq!(guid.vid_pid(), (0x0079, 0x0006));
        assert_eq!(
            guid.to_guid_string(),
            "{00060079-0000-0000-0000-504944564944}"
        );
    }

    #[test]
    fn dinput8_dll_is_available_on_windows() {
        assert!(is_dinput8_available());
    }

    #[test]
    fn rumble_gain_scaling_bounds() {
        assert_eq!(scale_rumble_to_gain(0, 0), 0);
        assert_eq!(scale_rumble_to_gain(65_535, 0), 10_000);
        assert_eq!(scale_rumble_to_gain(0, 65_535), 10_000);
        assert_eq!(scale_rumble_to_gain(32_768, 100), 5_000);
    }

    #[test]
    fn enum_game_controllers_succeeds_under_two_seconds() {
        let start = Instant::now();
        let di = DirectInput8::new().expect("DirectInput8::new should succeed");
        let devices = di
            .enum_game_controllers()
            .expect("enum_game_controllers should succeed");
        let elapsed = start.elapsed();
        println!(
            "DirectInput8 enumerated {} game controller(s) in {:?}",
            devices.len(),
            elapsed
        );
        for dev in &devices {
            println!(
                "  - {} (VID:{:04X} PID:{:04X}, {} btn, {} axes, {} pov, ff={})",
                dev.instance_name,
                dev.vid,
                dev.pid,
                dev.button_count,
                dev.axis_count,
                dev.pov_count,
                dev.supports_ff
            );
        }
        assert!(elapsed.as_millis() < 2000);
    }
}
