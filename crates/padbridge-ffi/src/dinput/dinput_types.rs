#![allow(non_camel_case_types, non_snake_case, dead_code)]

use std::ffi::c_void;
use std::fmt;

use crate::dinput::dinput_consts::{
    DIERR_INPUTLOST, DIERR_NOTACQUIRED, DIERR_OTHERAPPHASPRIO, DIERR_UNPLUGGED,
};
use crate::raw::{BYTE, DWORD, GUID, LONG, MAX_PATH, WORD, format_guid};

#[repr(C)]
#[derive(Copy, Clone)]
pub struct DIDEVICEINSTANCEW {
    pub dwSize: DWORD,
    pub guidInstance: GUID,
    pub guidProduct: GUID,
    pub dwDevType: DWORD,
    pub tszInstanceName: [u16; MAX_PATH],
    pub tszProductName: [u16; MAX_PATH],
    pub guidFFDriver: GUID,
    pub wUsagePage: WORD,
    pub wUsage: WORD,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct DIDEVICEOBJECTINSTANCEW {
    pub dwSize: DWORD,
    pub guidType: GUID,
    pub dwOfs: DWORD,
    pub dwType: DWORD,
    pub dwFlags: DWORD,
    pub tszName: [u16; MAX_PATH],
    pub dwFFMaxForce: DWORD,
    pub dwFFForceResolution: DWORD,
    pub wCollectionNumber: WORD,
    pub wDesignatorIndex: WORD,
    pub wUsagePage: WORD,
    pub wUsage: WORD,
    pub dwDimension: DWORD,
    pub wExponent: WORD,
    pub wReportId: WORD,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct DIDEVCAPS {
    pub dwSize: DWORD,
    pub dwFlags: DWORD,
    pub dwDevType: DWORD,
    pub dwAxes: DWORD,
    pub dwButtons: DWORD,
    pub dwPOVs: DWORD,
    pub dwFFSamplePeriod: DWORD,
    pub dwFFMinTimeResolution: DWORD,
    pub dwFirmwareRevision: DWORD,
    pub dwHardwareRevision: DWORD,
    pub dwFFDriverVersion: DWORD,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct DIJOYSTATE2 {
    pub lX: LONG,
    pub lY: LONG,
    pub lZ: LONG,
    pub lRx: LONG,
    pub lRy: LONG,
    pub lRz: LONG,
    pub rglSlider: [LONG; 2],
    pub rgdwPOV: [DWORD; 4],
    pub rgbButtons: [BYTE; 128],
    pub lVX: LONG,
    pub lVY: LONG,
    pub lVZ: LONG,
    pub lVRx: LONG,
    pub lVRy: LONG,
    pub lVRz: LONG,
    pub rglVSlider: [LONG; 2],
    pub lAX: LONG,
    pub lAY: LONG,
    pub lAZ: LONG,
    pub lARx: LONG,
    pub lARy: LONG,
    pub lARz: LONG,
    pub rglASlider: [LONG; 2],
    pub lFX: LONG,
    pub lFY: LONG,
    pub lFZ: LONG,
    pub lFRx: LONG,
    pub lFRy: LONG,
    pub lFRz: LONG,
    pub rglFSlider: [LONG; 2],
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct DIOBJECTDATAFORMAT {
    pub pguid: *const GUID,
    pub dwOfs: DWORD,
    pub dwType: DWORD,
    pub dwFlags: DWORD,
}

#[repr(C)]
pub struct DIDATAFORMAT {
    pub dwSize: DWORD,
    pub dwObjSize: DWORD,
    pub dwFlags: DWORD,
    pub dwDataSize: DWORD,
    pub dwNumObjs: DWORD,
    pub rgodf: *mut DIOBJECTDATAFORMAT,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct DIPROPHEADER {
    pub dwSize: DWORD,
    pub dwHeaderSize: DWORD,
    pub dwObj: DWORD,
    pub dwHow: DWORD,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct DIPROPDWORD {
    pub diph: DIPROPHEADER,
    pub dwData: DWORD,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct DIPROPRANGE {
    pub diph: DIPROPHEADER,
    pub lMin: LONG,
    pub lMax: LONG,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct DIENVELOPE {
    pub dwSize: DWORD,
    pub dwAttackLevel: DWORD,
    pub dwAttackTime: DWORD,
    pub dwFadeLevel: DWORD,
    pub dwFadeTime: DWORD,
}

#[repr(C)]
pub struct DIEFFECT {
    pub dwSize: DWORD,
    pub dwFlags: DWORD,
    pub dwDuration: DWORD,
    pub dwSamplePeriod: DWORD,
    pub dwGain: DWORD,
    pub dwTriggerButton: DWORD,
    pub dwTriggerRepeatInterval: DWORD,
    pub cAxes: DWORD,
    pub rgdwAxes: *mut DWORD,
    pub rglDirection: *mut LONG,
    pub lpEnvelope: *mut DIENVELOPE,
    pub cbTypeSpecificParams: DWORD,
    pub lpvTypeSpecificParams: *mut c_void,
    pub dwStartDelay: DWORD,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct DICONSTANTFORCE {
    pub lMagnitude: LONG,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct DIPERIODIC {
    pub dwMagnitude: DWORD,
    pub lOffset: LONG,
    pub dwPhase: DWORD,
    pub dwPeriod: DWORD,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct DirectInputError {
    pub hr: i32,
    pub context: &'static str,
}

impl DirectInputError {
    pub const fn new(context: &'static str, hr: i32) -> Self {
        Self { hr, context }
    }

    pub const fn is_input_lost(&self) -> bool {
        self.hr == DIERR_INPUTLOST
    }

    pub const fn is_not_acquired(&self) -> bool {
        self.hr == DIERR_NOTACQUIRED
    }

    pub const fn is_unplugged(&self) -> bool {
        self.hr == DIERR_UNPLUGGED
    }

    pub const fn is_focus_lost(&self) -> bool {
        self.hr == DIERR_INPUTLOST
            || self.hr == DIERR_NOTACQUIRED
            || self.hr == DIERR_OTHERAPPHASPRIO
    }
}

impl fmt::Display for DirectInputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} failed (HRESULT 0x{:08X})",
            self.context, self.hr as u32
        )
    }
}

impl std::error::Error for DirectInputError {}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct DeviceGuid(pub(super) GUID);

impl DeviceGuid {
    pub const fn from_raw_parts(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> Self {
        Self(GUID {
            data1,
            data2,
            data3,
            data4,
        })
    }

    pub fn to_guid_string(&self) -> String {
        format_guid(&self.0)
    }

    pub const fn vid_pid(&self) -> (u16, u16) {
        let vid = (self.0.data1 & 0xFFFF) as u16;
        let pid = ((self.0.data1 >> 16) & 0xFFFF) as u16;
        (vid, pid)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct DeviceCapabilities {
    pub axes: u32,
    pub buttons: u32,
    pub povs: u32,
    pub supports_ff: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnumeratedDevice {
    pub instance_guid: DeviceGuid,
    pub product_guid: DeviceGuid,
    pub instance_name: String,
    pub product_name: String,
    pub vid: u16,
    pub pid: u16,
    pub dev_type: u32,
    pub button_count: u8,
    pub axis_count: u8,
    pub pov_count: u8,
    pub supports_ff: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawJoyState2 {
    pub axes: [i32; 8],
    pub povs: [i32; 4],
    pub buttons: [bool; 128],
}

impl Default for RawJoyState2 {
    fn default() -> Self {
        Self {
            axes: [0; 8],
            povs: [-1; 4],
            buttons: [false; 128],
        }
    }
}
