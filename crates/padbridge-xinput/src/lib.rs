#![forbid(unsafe_code)]

pub mod shm;

use padbridge_core::state::{XboxButton, XboxGamepadState};

pub const XINPUT_GAMEPAD_DPAD_UP: u16 = XboxButton::DpadUp.bitmask();
pub const XINPUT_GAMEPAD_DPAD_DOWN: u16 = XboxButton::DpadDown.bitmask();
pub const XINPUT_GAMEPAD_DPAD_LEFT: u16 = XboxButton::DpadLeft.bitmask();
pub const XINPUT_GAMEPAD_DPAD_RIGHT: u16 = XboxButton::DpadRight.bitmask();
pub const XINPUT_GAMEPAD_START: u16 = XboxButton::Start.bitmask();
pub const XINPUT_GAMEPAD_BACK: u16 = XboxButton::Back.bitmask();
pub const XINPUT_GAMEPAD_LEFT_THUMB: u16 = XboxButton::LeftThumb.bitmask();
pub const XINPUT_GAMEPAD_RIGHT_THUMB: u16 = XboxButton::RightThumb.bitmask();
pub const XINPUT_GAMEPAD_LEFT_SHOULDER: u16 = XboxButton::LeftShoulder.bitmask();
pub const XINPUT_GAMEPAD_RIGHT_SHOULDER: u16 = XboxButton::RightShoulder.bitmask();
pub const XINPUT_GAMEPAD_GUIDE: u16 = XboxButton::Guide.bitmask();
pub const XINPUT_GAMEPAD_A: u16 = XboxButton::A.bitmask();
pub const XINPUT_GAMEPAD_B: u16 = XboxButton::B.bitmask();
pub const XINPUT_GAMEPAD_X: u16 = XboxButton::X.bitmask();
pub const XINPUT_GAMEPAD_Y: u16 = XboxButton::Y.bitmask();

pub const ERROR_SUCCESS: u32 = 0;
pub const ERROR_DEVICE_NOT_CONNECTED: u32 = 1167;

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct XInputGamepad {
    pub w_buttons: u16,
    pub b_left_trigger: u8,
    pub b_right_trigger: u8,
    pub s_thumb_lx: i16,
    pub s_thumb_ly: i16,
    pub s_thumb_rx: i16,
    pub s_thumb_ry: i16,
}

impl XInputGamepad {
    pub const fn to_u32_words(self) -> [u32; 3] {
        let btn = self.w_buttons.to_le_bytes();
        let w0 = u32::from_le_bytes([btn[0], btn[1], self.b_left_trigger, self.b_right_trigger]);
        let lx = self.s_thumb_lx.to_le_bytes();
        let ly = self.s_thumb_ly.to_le_bytes();
        let w1 = u32::from_le_bytes([lx[0], lx[1], ly[0], ly[1]]);
        let rx = self.s_thumb_rx.to_le_bytes();
        let ry = self.s_thumb_ry.to_le_bytes();
        let w2 = u32::from_le_bytes([rx[0], rx[1], ry[0], ry[1]]);
        [w0, w1, w2]
    }

    pub const fn from_u32_words(words: [u32; 3]) -> Self {
        let b0 = words[0].to_le_bytes();
        let b1 = words[1].to_le_bytes();
        let b2 = words[2].to_le_bytes();
        Self {
            w_buttons: u16::from_le_bytes([b0[0], b0[1]]),
            b_left_trigger: b0[2],
            b_right_trigger: b0[3],
            s_thumb_lx: i16::from_le_bytes([b1[0], b1[1]]),
            s_thumb_ly: i16::from_le_bytes([b1[2], b1[3]]),
            s_thumb_rx: i16::from_le_bytes([b2[0], b2[1]]),
            s_thumb_ry: i16::from_le_bytes([b2[2], b2[3]]),
        }
    }
}

impl From<&XboxGamepadState> for XInputGamepad {
    fn from(state: &XboxGamepadState) -> Self {
        Self {
            w_buttons: state.buttons,
            b_left_trigger: state.left_trigger,
            b_right_trigger: state.right_trigger,
            s_thumb_lx: state.thumb_lx,
            s_thumb_ly: state.thumb_ly,
            s_thumb_rx: state.thumb_rx,
            s_thumb_ry: state.thumb_ry,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct XInputState {
    pub dw_packet_number: u32,
    pub gamepad: XInputGamepad,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct XInputVibration {
    pub w_left_motor_speed: u16,
    pub w_right_motor_speed: u16,
}

#[cfg(test)]
mod tests {
    use core::mem::size_of;

    use super::*;

    #[test]
    fn xinput_struct_sizes_match_abi() {
        assert_eq!(size_of::<XInputGamepad>(), 12);
        assert_eq!(size_of::<XInputState>(), 16);
        assert_eq!(size_of::<XInputVibration>(), 4);
    }

    #[test]
    fn xinput_constants_match_core_xbox_button_bitmasks() {
        let pairs = [
            (XboxButton::DpadUp, XINPUT_GAMEPAD_DPAD_UP, 0x0001),
            (XboxButton::DpadDown, XINPUT_GAMEPAD_DPAD_DOWN, 0x0002),
            (XboxButton::DpadLeft, XINPUT_GAMEPAD_DPAD_LEFT, 0x0004),
            (XboxButton::DpadRight, XINPUT_GAMEPAD_DPAD_RIGHT, 0x0008),
            (XboxButton::Start, XINPUT_GAMEPAD_START, 0x0010),
            (XboxButton::Back, XINPUT_GAMEPAD_BACK, 0x0020),
            (XboxButton::LeftThumb, XINPUT_GAMEPAD_LEFT_THUMB, 0x0040),
            (XboxButton::RightThumb, XINPUT_GAMEPAD_RIGHT_THUMB, 0x0080),
            (
                XboxButton::LeftShoulder,
                XINPUT_GAMEPAD_LEFT_SHOULDER,
                0x0100,
            ),
            (
                XboxButton::RightShoulder,
                XINPUT_GAMEPAD_RIGHT_SHOULDER,
                0x0200,
            ),
            (XboxButton::Guide, XINPUT_GAMEPAD_GUIDE, 0x0400),
            (XboxButton::A, XINPUT_GAMEPAD_A, 0x1000),
            (XboxButton::B, XINPUT_GAMEPAD_B, 0x2000),
            (XboxButton::X, XINPUT_GAMEPAD_X, 0x4000),
            (XboxButton::Y, XINPUT_GAMEPAD_Y, 0x8000),
        ];

        assert_eq!(pairs.len(), XboxButton::ALL.len());
        let mut combined = 0_u16;
        for (button, xinput_const, expected_abi) in pairs {
            assert_eq!(button.bitmask(), xinput_const);
            assert_eq!(xinput_const, expected_abi);
            assert_eq!(xinput_const.count_ones(), 1);
            assert_eq!(
                combined & xinput_const,
                0,
                "duplicate bitmask for {button:?}"
            );
            combined |= xinput_const;
        }
    }
}
