#![allow(non_camel_case_types, non_snake_case, dead_code)]

use crate::raw::{BOOL, DWORD, GUID, HRESULT};

pub const DIRECTINPUT_VERSION: DWORD = 0x0800;

pub const DI8DEVCLASS_GAMECTRL: DWORD = 4;
pub const DIEDFL_ATTACHEDONLY: DWORD = 0x0000_0001;

pub const DIENUM_STOP: BOOL = 0;
pub const DIENUM_CONTINUE: BOOL = 1;

pub const DISCL_EXCLUSIVE: DWORD = 0x0000_0001;
pub const DISCL_NONEXCLUSIVE: DWORD = 0x0000_0002;
pub const DISCL_FOREGROUND: DWORD = 0x0000_0004;
pub const DISCL_BACKGROUND: DWORD = 0x0000_0008;

pub const DIPH_DEVICE: DWORD = 0;
pub const DIPH_BYOFFSET: DWORD = 1;
pub const DIPH_BYID: DWORD = 2;

pub const DIPROP_RANGE: *const GUID = std::ptr::without_provenance(4);
pub const DIPROP_DEADZONE: *const GUID = std::ptr::without_provenance(5);
pub const DIPROP_AUTOCENTER: *const GUID = std::ptr::without_provenance(9);

pub const DIDF_ABSAXIS: DWORD = 0x0000_0001;

pub const DIDFT_AXIS: DWORD = 0x0000_0003;
pub const DIDFT_BUTTON: DWORD = 0x0000_000C;
pub const DIDFT_POV: DWORD = 0x0000_0010;
pub const DIDFT_ANYINSTANCE: DWORD = 0x00FF_FF00;
pub const DIDFT_OPTIONAL: DWORD = 0x8000_0000;

pub const DIDC_FORCEFEEDBACK: DWORD = 0x0000_0100;
pub const DIDOI_FFACTUATOR: DWORD = 0x0000_0001;

pub const DIEFF_OBJECTOFFSETS: DWORD = 0x0000_0002;
pub const DIEFF_CARTESIAN: DWORD = 0x0000_0010;
pub const DIEP_DURATION: DWORD = 0x0000_0001;
pub const DIEP_GAIN: DWORD = 0x0000_0004;
pub const DIEP_TRIGGERBUTTON: DWORD = 0x0000_0008;
pub const DIEP_AXES: DWORD = 0x0000_0020;
pub const DIEP_DIRECTION: DWORD = 0x0000_0040;
pub const DIEP_TYPESPECIFICPARAMS: DWORD = 0x0000_0100;
pub const DIEP_START: DWORD = 0x2000_0000;
pub const DIES_SOLO: DWORD = 0x0000_0001;
pub const DIEB_NOTRIGGER: DWORD = 0xFFFF_FFFF;
pub const DI_FFNOMINALMAX: DWORD = 10_000;

pub const DI_OK: HRESULT = 0;
pub const DI_NOEFFECT: HRESULT = 1;
pub const DIERR_INPUTLOST: HRESULT = 0x8007_001Eu32 as HRESULT;
pub const DIERR_NOTACQUIRED: HRESULT = 0x8007_000Cu32 as HRESULT;
pub const DIERR_OTHERAPPHASPRIO: HRESULT = 0x8007_0005u32 as HRESULT;
pub const DIERR_UNPLUGGED: HRESULT = 0x8004_0209u32 as HRESULT;

pub const IID_IDIRECTINPUT8W: GUID = GUID {
    data1: 0xBF79_8031,
    data2: 0x483A,
    data3: 0x4DA2,
    data4: [0xAA, 0x99, 0x5D, 0x64, 0xED, 0x36, 0x97, 0x00],
};

const fn dinput_std_guid(data1: u32) -> GUID {
    GUID {
        data1,
        data2: 0xC9F3,
        data3: 0x11CF,
        data4: [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00],
    }
}

const fn dinput_ff_guid(data1: u32) -> GUID {
    GUID {
        data1,
        data2: 0x8E33,
        data3: 0x11D0,
        data4: [0x9A, 0xD0, 0x00, 0xA0, 0xC9, 0xA0, 0x6E, 0x35],
    }
}

pub const GUID_XAXIS: GUID = dinput_std_guid(0xA36D_02E0);
pub const GUID_YAXIS: GUID = dinput_std_guid(0xA36D_02E1);
pub const GUID_ZAXIS: GUID = dinput_std_guid(0xA36D_02E2);
pub const GUID_RXAXIS: GUID = dinput_std_guid(0xA36D_02F4);
pub const GUID_RYAXIS: GUID = dinput_std_guid(0xA36D_02F5);
pub const GUID_RZAXIS: GUID = dinput_std_guid(0xA36D_02E3);
pub const GUID_SLIDER: GUID = dinput_std_guid(0xA36D_02E4);
pub const GUID_BUTTON: GUID = dinput_std_guid(0xA36D_02F0);
pub const GUID_POV: GUID = dinput_std_guid(0xA36D_02F2);

pub const GUID_CONSTANT_FORCE: GUID = dinput_ff_guid(0x1354_1C20);
pub const GUID_SINE: GUID = dinput_ff_guid(0x1354_1C23);
