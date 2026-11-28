#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum RawAxisId {
    X,
    Y,
    Z,
    Rx,
    Ry,
    Rz,
    Slider0,
    Slider1,
}

impl RawAxisId {
    pub const ALL: [RawAxisId; 8] = [
        RawAxisId::X,
        RawAxisId::Y,
        RawAxisId::Z,
        RawAxisId::Rx,
        RawAxisId::Ry,
        RawAxisId::Rz,
        RawAxisId::Slider0,
        RawAxisId::Slider1,
    ];

    pub const fn index(self) -> usize {
        match self {
            RawAxisId::X => 0,
            RawAxisId::Y => 1,
            RawAxisId::Z => 2,
            RawAxisId::Rx => 3,
            RawAxisId::Ry => 4,
            RawAxisId::Rz => 5,
            RawAxisId::Slider0 => 6,
            RawAxisId::Slider1 => 7,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            RawAxisId::X => "X",
            RawAxisId::Y => "Y",
            RawAxisId::Z => "Z",
            RawAxisId::Rx => "Rx",
            RawAxisId::Ry => "Ry",
            RawAxisId::Rz => "Rz",
            RawAxisId::Slider0 => "Slider0",
            RawAxisId::Slider1 => "Slider1",
        }
    }

    pub const fn to_config_name(self) -> &'static str {
        match self {
            RawAxisId::X => "x",
            RawAxisId::Y => "y",
            RawAxisId::Z => "z",
            RawAxisId::Rx => "rx",
            RawAxisId::Ry => "ry",
            RawAxisId::Rz => "rz",
            RawAxisId::Slider0 => "slider0",
            RawAxisId::Slider1 => "slider1",
        }
    }

    pub fn from_config_name(name: &str) -> Option<Self> {
        match name {
            "x" => Some(RawAxisId::X),
            "y" => Some(RawAxisId::Y),
            "z" => Some(RawAxisId::Z),
            "rx" => Some(RawAxisId::Rx),
            "ry" => Some(RawAxisId::Ry),
            "rz" => Some(RawAxisId::Rz),
            "slider0" => Some(RawAxisId::Slider0),
            "slider1" => Some(RawAxisId::Slider1),
            _ => None,
        }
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

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum XboxButton {
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    Start,
    Back,
    LeftThumb,
    RightThumb,
    LeftShoulder,
    RightShoulder,
    Guide,
    A,
    B,
    X,
    Y,
}

impl XboxButton {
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
        match self {
            XboxButton::DpadUp => 0x0001,
            XboxButton::DpadDown => 0x0002,
            XboxButton::DpadLeft => 0x0004,
            XboxButton::DpadRight => 0x0008,
            XboxButton::Start => 0x0010,
            XboxButton::Back => 0x0020,
            XboxButton::LeftThumb => 0x0040,
            XboxButton::RightThumb => 0x0080,
            XboxButton::LeftShoulder => 0x0100,
            XboxButton::RightShoulder => 0x0200,
            XboxButton::Guide => 0x0400,
            XboxButton::A => 0x1000,
            XboxButton::B => 0x2000,
            XboxButton::X => 0x4000,
            XboxButton::Y => 0x8000,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            XboxButton::DpadUp => "D-Pad Up",
            XboxButton::DpadDown => "D-Pad Down",
            XboxButton::DpadLeft => "D-Pad Left",
            XboxButton::DpadRight => "D-Pad Right",
            XboxButton::Start => "Start",
            XboxButton::Back => "Back",
            XboxButton::LeftThumb => "L3 (Left Stick)",
            XboxButton::RightThumb => "R3 (Right Stick)",
            XboxButton::LeftShoulder => "LB",
            XboxButton::RightShoulder => "RB",
            XboxButton::Guide => "Guide",
            XboxButton::A => "A",
            XboxButton::B => "B",
            XboxButton::X => "X",
            XboxButton::Y => "Y",
        }
    }

    pub const fn to_config_key(self) -> &'static str {
        match self {
            XboxButton::DpadUp => "dpad_up",
            XboxButton::DpadDown => "dpad_down",
            XboxButton::DpadLeft => "dpad_left",
            XboxButton::DpadRight => "dpad_right",
            XboxButton::Start => "start",
            XboxButton::Back => "back",
            XboxButton::LeftThumb => "left_thumb",
            XboxButton::RightThumb => "right_thumb",
            XboxButton::LeftShoulder => "left_shoulder",
            XboxButton::RightShoulder => "right_shoulder",
            XboxButton::Guide => "guide",
            XboxButton::A => "a",
            XboxButton::B => "b",
            XboxButton::X => "x",
            XboxButton::Y => "y",
        }
    }

    pub fn from_config_key(key: &str) -> Option<Self> {
        match key {
            "dpad_up" => Some(XboxButton::DpadUp),
            "dpad_down" => Some(XboxButton::DpadDown),
            "dpad_left" => Some(XboxButton::DpadLeft),
            "dpad_right" => Some(XboxButton::DpadRight),
            "start" => Some(XboxButton::Start),
            "back" => Some(XboxButton::Back),
            "left_thumb" => Some(XboxButton::LeftThumb),
            "right_thumb" => Some(XboxButton::RightThumb),
            "left_shoulder" => Some(XboxButton::LeftShoulder),
            "right_shoulder" => Some(XboxButton::RightShoulder),
            "guide" => Some(XboxButton::Guide),
            "a" => Some(XboxButton::A),
            "b" => Some(XboxButton::B),
            "x" => Some(XboxButton::X),
            "y" => Some(XboxButton::Y),
            _ => None,
        }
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
