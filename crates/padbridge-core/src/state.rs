#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum RawAxisId {
    X = 0,
    Y = 1,
    Z = 2,
    Rx = 3,
    Ry = 4,
    Rz = 5,
    Slider0 = 6,
    Slider1 = 7,
}

struct AxisSpec {
    id: RawAxisId,
    label: &'static str,
    config_name: &'static str,
}

const fn axis_spec(id: RawAxisId, label: &'static str, config_name: &'static str) -> AxisSpec {
    AxisSpec {
        id,
        label,
        config_name,
    }
}

const RAW_AXIS_TABLE: [AxisSpec; 8] = [
    axis_spec(RawAxisId::X, "X", "x"),
    axis_spec(RawAxisId::Y, "Y", "y"),
    axis_spec(RawAxisId::Z, "Z", "z"),
    axis_spec(RawAxisId::Rx, "Rx", "rx"),
    axis_spec(RawAxisId::Ry, "Ry", "ry"),
    axis_spec(RawAxisId::Rz, "Rz", "rz"),
    axis_spec(RawAxisId::Slider0, "Slider0", "slider0"),
    axis_spec(RawAxisId::Slider1, "Slider1", "slider1"),
];

const _: () = {
    let mut i = 0;
    while i < RAW_AXIS_TABLE.len() {
        assert!(RAW_AXIS_TABLE[i].id as usize == i);
        i += 1;
    }
};

impl RawAxisId {
    pub const ALL: [RawAxisId; 8] = {
        let mut out = [RawAxisId::X; 8];
        let mut i = 0;
        while i < RAW_AXIS_TABLE.len() {
            out[i] = RAW_AXIS_TABLE[i].id;
            i += 1;
        }
        out
    };

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn label(self) -> &'static str {
        RAW_AXIS_TABLE[self as usize].label
    }

    pub const fn to_config_name(self) -> &'static str {
        RAW_AXIS_TABLE[self as usize].config_name
    }

    pub fn from_config_name(name: &str) -> Option<Self> {
        RAW_AXIS_TABLE
            .iter()
            .find(|spec| spec.config_name == name)
            .map(|spec| spec.id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawInputState {
    pub axes: [i32; 8],
    pub buttons: [bool; 128],
    pub povs: [i32; 2],
}

impl Default for RawInputState {
    fn default() -> Self {
        Self {
            axes: [0; 8],
            buttons: [false; 128],
            povs: [-1, -1],
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum DeviceStatus {
    Connected,
    Disconnected,
}

impl DeviceStatus {
    pub const fn label(self) -> &'static str {
        match self {
            DeviceStatus::Connected => "Connected",
            DeviceStatus::Disconnected => "Disconnected",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub vid: u16,
    pub pid: u16,
    pub guid: String,
    pub button_count: u8,
    pub axis_count: u8,
    pub pov_count: u8,
    pub supports_ff: bool,
    pub status: DeviceStatus,
}

#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum XboxButton {
    DpadUp = 0,
    DpadDown = 1,
    DpadLeft = 2,
    DpadRight = 3,
    Start = 4,
    Back = 5,
    LeftThumb = 6,
    RightThumb = 7,
    LeftShoulder = 8,
    RightShoulder = 9,
    Guide = 10,
    A = 11,
    B = 12,
    X = 13,
    Y = 14,
}

struct XboxButtonSpec {
    button: XboxButton,
    bitmask: u16,
    label: &'static str,
    config_key: &'static str,
}

const fn btn_spec(
    button: XboxButton,
    bitmask: u16,
    label: &'static str,
    config_key: &'static str,
) -> XboxButtonSpec {
    XboxButtonSpec {
        button,
        bitmask,
        label,
        config_key,
    }
}

const XBOX_BUTTON_TABLE: [XboxButtonSpec; 15] = [
    btn_spec(XboxButton::DpadUp, 0x0001, "D-Pad Up", "dpad_up"),
    btn_spec(XboxButton::DpadDown, 0x0002, "D-Pad Down", "dpad_down"),
    btn_spec(XboxButton::DpadLeft, 0x0004, "D-Pad Left", "dpad_left"),
    btn_spec(XboxButton::DpadRight, 0x0008, "D-Pad Right", "dpad_right"),
    btn_spec(XboxButton::Start, 0x0010, "Start", "start"),
    btn_spec(XboxButton::Back, 0x0020, "Back", "back"),
    btn_spec(
        XboxButton::LeftThumb,
        0x0040,
        "L3 (Left Stick)",
        "left_thumb",
    ),
    btn_spec(
        XboxButton::RightThumb,
        0x0080,
        "R3 (Right Stick)",
        "right_thumb",
    ),
    btn_spec(XboxButton::LeftShoulder, 0x0100, "LB", "left_shoulder"),
    btn_spec(XboxButton::RightShoulder, 0x0200, "RB", "right_shoulder"),
    btn_spec(XboxButton::Guide, 0x0400, "Guide", "guide"),
    btn_spec(XboxButton::A, 0x1000, "A", "a"),
    btn_spec(XboxButton::B, 0x2000, "B", "b"),
    btn_spec(XboxButton::X, 0x4000, "X", "x"),
    btn_spec(XboxButton::Y, 0x8000, "Y", "y"),
];

const _: () = {
    let mut i = 0;
    while i < XBOX_BUTTON_TABLE.len() {
        assert!(XBOX_BUTTON_TABLE[i].button as usize == i);
        i += 1;
    }
};

impl XboxButton {
    pub const ALL: [XboxButton; 15] = {
        let mut out = [XboxButton::DpadUp; 15];
        let mut i = 0;
        while i < XBOX_BUTTON_TABLE.len() {
            out[i] = XBOX_BUTTON_TABLE[i].button;
            i += 1;
        }
        out
    };

    pub const ALL_MAPPABLE: [XboxButton; 11] = [
        XboxButton::A,
        XboxButton::B,
        XboxButton::X,
        XboxButton::Y,
        XboxButton::LeftShoulder,
        XboxButton::RightShoulder,
        XboxButton::Back,
        XboxButton::Start,
        XboxButton::LeftThumb,
        XboxButton::RightThumb,
        XboxButton::Guide,
    ];

    pub const fn bitmask(self) -> u16 {
        XBOX_BUTTON_TABLE[self as usize].bitmask
    }

    pub const fn label(self) -> &'static str {
        XBOX_BUTTON_TABLE[self as usize].label
    }

    pub const fn to_config_key(self) -> &'static str {
        XBOX_BUTTON_TABLE[self as usize].config_key
    }

    pub fn from_config_key(key: &str) -> Option<Self> {
        XBOX_BUTTON_TABLE
            .iter()
            .find(|spec| spec.config_key == key)
            .map(|spec| spec.button)
    }
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct XboxGamepadState {
    pub buttons: u16,
    pub left_trigger: u8,
    pub right_trigger: u8,
    pub thumb_lx: i16,
    pub thumb_ly: i16,
    pub thumb_rx: i16,
    pub thumb_ry: i16,
}

impl XboxGamepadState {
    pub const fn is_pressed(&self, button: XboxButton) -> bool {
        (self.buttons & button.bitmask()) != 0
    }

    pub fn set_button(&mut self, button: XboxButton, pressed: bool) {
        if pressed {
            self.buttons |= button.bitmask();
        } else {
            self.buttons &= !button.bitmask();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xbox_button_config_key_round_trips_all_variants() {
        for btn in XboxButton::ALL {
            let key = btn.to_config_key();
            assert!(!key.is_empty());
            assert_eq!(XboxButton::from_config_key(key), Some(btn));
        }
        assert_eq!(XboxButton::from_config_key(""), None);
        assert_eq!(XboxButton::from_config_key("A"), None);
        assert_eq!(XboxButton::from_config_key("unknown_btn"), None);
    }

    #[test]
    fn raw_axis_config_name_round_trips_all_variants() {
        for (expected_idx, axis) in RawAxisId::ALL.into_iter().enumerate() {
            assert_eq!(axis.index(), expected_idx);
            let name = axis.to_config_name();
            assert!(!name.is_empty());
            assert_eq!(RawAxisId::from_config_name(name), Some(axis));
        }
        assert_eq!(RawAxisId::from_config_name(""), None);
        assert_eq!(RawAxisId::from_config_name("X"), None);
        assert_eq!(RawAxisId::from_config_name("slider2"), None);
    }
}
