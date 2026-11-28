#![allow(non_camel_case_types, non_snake_case, dead_code)]

use std::ffi::c_void;
use std::fmt;
use std::marker::PhantomData;

use crate::raw::{
    BOOL, BYTE, DWORD, FreeLibrary, GUID, GetModuleHandleW, GetProcAddress, HINSTANCE, HRESULT,
    HWND, LONG, LoadLibraryW, MAX_PATH, ULONG, WORD, format_guid, from_wide_null, to_wide_null,
};
use crate::window::WindowHandle;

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

type DirectInput8CreateFn = unsafe extern "system" fn(
    hinst: HINSTANCE,
    dwVersion: DWORD,
    riidltf: *const GUID,
    ppvOut: *mut *mut c_void,
    punkOuter: *mut c_void,
) -> HRESULT;

type EnumDevicesCallbackW =
    unsafe extern "system" fn(lpddi: *const DIDEVICEINSTANCEW, pvRef: *mut c_void) -> BOOL;

type EnumObjectsCallbackW =
    unsafe extern "system" fn(lpddoi: *const DIDEVICEOBJECTINSTANCEW, pvRef: *mut c_void) -> BOOL;

#[repr(C)]
struct IDirectInput8W {
    lp_vtbl: *const IDirectInput8WVtbl,
}

#[repr(C)]
struct IDirectInput8WVtbl {
    QueryInterface: unsafe extern "system" fn(
        this: *mut IDirectInput8W,
        riid: *const GUID,
        ppv_obj: *mut *mut c_void,
    ) -> HRESULT,
    AddRef: unsafe extern "system" fn(this: *mut IDirectInput8W) -> ULONG,
    Release: unsafe extern "system" fn(this: *mut IDirectInput8W) -> ULONG,
    CreateDevice: unsafe extern "system" fn(
        this: *mut IDirectInput8W,
        rguid: *const GUID,
        device: *mut *mut IDirectInputDevice8W,
        unk_outer: *mut c_void,
    ) -> HRESULT,
    EnumDevices: unsafe extern "system" fn(
        this: *mut IDirectInput8W,
        dev_type: DWORD,
        callback: EnumDevicesCallbackW,
        pv_ref: *mut c_void,
        flags: DWORD,
    ) -> HRESULT,
    GetDeviceStatus:
        unsafe extern "system" fn(this: *mut IDirectInput8W, rguid: *const GUID) -> HRESULT,
    RunControlPanel:
        unsafe extern "system" fn(this: *mut IDirectInput8W, hwnd: HWND, flags: DWORD) -> HRESULT,
    Initialize: unsafe extern "system" fn(
        this: *mut IDirectInput8W,
        hinst: HINSTANCE,
        version: DWORD,
    ) -> HRESULT,
    FindDevice: unsafe extern "system" fn(
        this: *mut IDirectInput8W,
        rguid_class: *const GUID,
        name: *const u16,
        rguid_instance: *mut GUID,
    ) -> HRESULT,
    EnumDevicesBySemantics: unsafe extern "system" fn(
        this: *mut IDirectInput8W,
        user_name: *const u16,
        action_format: *mut c_void,
        callback: *const c_void,
        pv_ref: *mut c_void,
        flags: DWORD,
    ) -> HRESULT,
    ConfigureDevices: unsafe extern "system" fn(
        this: *mut IDirectInput8W,
        callback: *const c_void,
        params: *mut c_void,
        flags: DWORD,
        pv_ref: *mut c_void,
    ) -> HRESULT,
}

#[repr(C)]
struct IDirectInputDevice8W {
    lp_vtbl: *const IDirectInputDevice8WVtbl,
}

#[repr(C)]
struct IDirectInputDevice8WVtbl {
    QueryInterface: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        riid: *const GUID,
        ppv_obj: *mut *mut c_void,
    ) -> HRESULT,
    AddRef: unsafe extern "system" fn(this: *mut IDirectInputDevice8W) -> ULONG,
    Release: unsafe extern "system" fn(this: *mut IDirectInputDevice8W) -> ULONG,
    GetCapabilities:
        unsafe extern "system" fn(this: *mut IDirectInputDevice8W, caps: *mut DIDEVCAPS) -> HRESULT,
    EnumObjects: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        callback: EnumObjectsCallbackW,
        pv_ref: *mut c_void,
        flags: DWORD,
    ) -> HRESULT,
    GetProperty: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        rguid_prop: *const GUID,
        pdiph: *mut DIPROPHEADER,
    ) -> HRESULT,
    SetProperty: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        rguid_prop: *const GUID,
        pdiph: *const DIPROPHEADER,
    ) -> HRESULT,
    Acquire: unsafe extern "system" fn(this: *mut IDirectInputDevice8W) -> HRESULT,
    Unacquire: unsafe extern "system" fn(this: *mut IDirectInputDevice8W) -> HRESULT,
    GetDeviceState: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        cb_data: DWORD,
        lpv_data: *mut c_void,
    ) -> HRESULT,
    GetDeviceData: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        cb_object_data: DWORD,
        rgdod: *mut c_void,
        pdw_in_out: *mut DWORD,
        flags: DWORD,
    ) -> HRESULT,
    SetDataFormat: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        lpdf: *const DIDATAFORMAT,
    ) -> HRESULT,
    SetEventNotification:
        unsafe extern "system" fn(this: *mut IDirectInputDevice8W, event: *mut c_void) -> HRESULT,
    SetCooperativeLevel: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        hwnd: HWND,
        flags: DWORD,
    ) -> HRESULT,
    GetObjectInfo: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        pdidoi: *mut DIDEVICEOBJECTINSTANCEW,
        obj: DWORD,
        how: DWORD,
    ) -> HRESULT,
    GetDeviceInfo: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        pdidi: *mut DIDEVICEINSTANCEW,
    ) -> HRESULT,
    RunControlPanel: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        hwnd: HWND,
        flags: DWORD,
    ) -> HRESULT,
    Initialize: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        hinst: HINSTANCE,
        version: DWORD,
        rguid: *const GUID,
    ) -> HRESULT,
    CreateEffect: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        rguid: *const GUID,
        lpeff: *const DIEFFECT,
        ppdeff: *mut *mut IDirectInputEffect,
        punk_outer: *mut c_void,
    ) -> HRESULT,
    EnumEffects: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        callback: *const c_void,
        pv_ref: *mut c_void,
        eff_type: DWORD,
    ) -> HRESULT,
    GetEffectInfo: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        pdei: *mut c_void,
        rguid: *const GUID,
    ) -> HRESULT,
    GetForceFeedbackState:
        unsafe extern "system" fn(this: *mut IDirectInputDevice8W, pdw_out: *mut DWORD) -> HRESULT,
    SendForceFeedbackCommand:
        unsafe extern "system" fn(this: *mut IDirectInputDevice8W, flags: DWORD) -> HRESULT,
    EnumCreatedEffectObjects: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        callback: *const c_void,
        pv_ref: *mut c_void,
        flags: DWORD,
    ) -> HRESULT,
    Escape:
        unsafe extern "system" fn(this: *mut IDirectInputDevice8W, pesc: *mut c_void) -> HRESULT,
    Poll: unsafe extern "system" fn(this: *mut IDirectInputDevice8W) -> HRESULT,
    SendDeviceData: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        cb_object_data: DWORD,
        rgdod: *const c_void,
        pdw_in_out: *mut DWORD,
        flags: DWORD,
    ) -> HRESULT,
    EnumEffectsInFile: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        file_name: *const u16,
        callback: *const c_void,
        pv_ref: *mut c_void,
        flags: DWORD,
    ) -> HRESULT,
    WriteEffectToFile: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        file_name: *const u16,
        entries: DWORD,
        rg_file_eff: *mut c_void,
        flags: DWORD,
    ) -> HRESULT,
    BuildActionMap: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        lpdiaf: *mut c_void,
        user_name: *const u16,
        flags: DWORD,
    ) -> HRESULT,
    SetActionMap: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        lpdiaf: *mut c_void,
        user_name: *const u16,
        flags: DWORD,
    ) -> HRESULT,
    GetImageInfo: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        lpdi_dev_img_info_header: *mut c_void,
    ) -> HRESULT,
}

#[repr(C)]
struct IDirectInputEffect {
    lp_vtbl: *const IDirectInputEffectVtbl,
}

#[repr(C)]
struct IDirectInputEffectVtbl {
    QueryInterface: unsafe extern "system" fn(
        this: *mut IDirectInputEffect,
        riid: *const GUID,
        ppv_obj: *mut *mut c_void,
    ) -> HRESULT,
    AddRef: unsafe extern "system" fn(this: *mut IDirectInputEffect) -> ULONG,
    Release: unsafe extern "system" fn(this: *mut IDirectInputEffect) -> ULONG,
    Initialize: unsafe extern "system" fn(
        this: *mut IDirectInputEffect,
        hinst: HINSTANCE,
        version: DWORD,
        rguid: *const GUID,
    ) -> HRESULT,
    GetEffectGuid:
        unsafe extern "system" fn(this: *mut IDirectInputEffect, pguid: *mut GUID) -> HRESULT,
    GetParameters: unsafe extern "system" fn(
        this: *mut IDirectInputEffect,
        peff: *mut DIEFFECT,
        flags: DWORD,
    ) -> HRESULT,
    SetParameters: unsafe extern "system" fn(
        this: *mut IDirectInputEffect,
        peff: *const DIEFFECT,
        flags: DWORD,
    ) -> HRESULT,
    Start: unsafe extern "system" fn(
        this: *mut IDirectInputEffect,
        iterations: DWORD,
        flags: DWORD,
    ) -> HRESULT,
    Stop: unsafe extern "system" fn(this: *mut IDirectInputEffect) -> HRESULT,
    GetEffectStatus:
        unsafe extern "system" fn(this: *mut IDirectInputEffect, pdw_flags: *mut DWORD) -> HRESULT,
    Download: unsafe extern "system" fn(this: *mut IDirectInputEffect) -> HRESULT,
    Unload: unsafe extern "system" fn(this: *mut IDirectInputEffect) -> HRESULT,
    Escape: unsafe extern "system" fn(this: *mut IDirectInputEffect, pesc: *mut c_void) -> HRESULT,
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
pub struct DeviceGuid(GUID);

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

struct DInputLibrary {
    create_fn: DirectInput8CreateFn,
}

static DINPUT_LIB: std::sync::OnceLock<Result<DInputLibrary, DirectInputError>> =
    std::sync::OnceLock::new();

impl DInputLibrary {
    fn get() -> Result<&'static Self, DirectInputError> {
        DINPUT_LIB
            .get_or_init(|| {
                let wide = to_wide_null("dinput8.dll");
                // SAFETY: `wide` is a null-terminated UTF-16 DLL name; kept loaded for process lifetime.
                let module = unsafe { LoadLibraryW(wide.as_ptr()) };
                if module.is_null() {
                    return Err(DirectInputError::new(
                        "LoadLibraryW(dinput8.dll)",
                        0x8007_007Eu32 as i32,
                    ));
                }

                // SAFETY: `c"DirectInput8Create"` is a valid null-terminated ASCII export name.
                let proc =
                    unsafe { GetProcAddress(module, c"DirectInput8Create".as_ptr().cast::<u8>()) };
                if proc.is_null() {
                    // SAFETY: Clean up loaded module before returning error.
                    unsafe {
                        FreeLibrary(module);
                    }
                    return Err(DirectInputError::new(
                        "GetProcAddress(DirectInput8Create)",
                        0x8007_007Fu32 as i32,
                    ));
                }

                // SAFETY: `DirectInput8Create` in `dinput8.dll` has the exact `DirectInput8CreateFn` C ABI signature.
                let create_fn: DirectInput8CreateFn = unsafe { std::mem::transmute(proc) };
                Ok(Self { create_fn })
            })
            .as_ref()
            .map_err(Clone::clone)
    }
}

pub fn is_dinput8_available() -> bool {
    DInputLibrary::get().is_ok()
}

/// Process-wide serialization lock for `dinput8.dll` COM object creation and HID device enumeration
/// (`DirectInput8Create`, `EnumDevices`, `CreateDevice`, `Release`) so concurrent UI + mapper threads
/// never race inside `dinput8.dll`'s internal HID enumeration lock.
static DINPUT_COM_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Safe wrapper over `IDirectInput8W`. Confined to the creating thread (`!Send`, `!Sync`).
pub struct DirectInput8 {
    ptr: *mut IDirectInput8W,
    _not_send: PhantomData<*mut ()>,
}

impl DirectInput8 {
    pub fn new() -> Result<Self, DirectInputError> {
        let _guard = DINPUT_COM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let lib = DInputLibrary::get()?;
        // SAFETY: `GetModuleHandleW(null)` retrieves the current process module handle.
        let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
        let mut raw_di: *mut c_void = std::ptr::null_mut();

        // SAFETY: Passes valid `hinst`, `DIRECTINPUT_VERSION`, `IID_IDIRECTINPUT8W`, and out-pointer.
        let hr = unsafe {
            (lib.create_fn)(
                hinst,
                DIRECTINPUT_VERSION,
                &IID_IDIRECTINPUT8W,
                &mut raw_di,
                std::ptr::null_mut(),
            )
        };
        if hr < 0 || raw_di.is_null() {
            return Err(DirectInputError::new("DirectInput8Create", hr));
        }

        Ok(Self {
            ptr: raw_di.cast::<IDirectInput8W>(),
            _not_send: PhantomData,
        })
    }

    pub fn enum_game_controllers(&self) -> Result<Vec<EnumeratedDevice>, DirectInputError> {
        self.enum_game_controllers_inner(true)
    }

    pub fn enum_game_controllers_fast(&self) -> Result<Vec<EnumeratedDevice>, DirectInputError> {
        self.enum_game_controllers_inner(false)
    }

    fn enum_game_controllers_inner(
        &self,
        query_caps: bool,
    ) -> Result<Vec<EnumeratedDevice>, DirectInputError> {
        let mut raw_instances: Vec<DIDEVICEINSTANCEW> = Vec::new();
        {
            let _guard = DINPUT_COM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let vec_ptr = (&raw mut raw_instances).cast::<c_void>();

            // SAFETY: `self.ptr` is a valid `IDirectInput8W` pointer and `vec_ptr` outlives `EnumDevices`.
            let hr = unsafe {
                ((*(*self.ptr).lp_vtbl).EnumDevices)(
                    self.ptr,
                    DI8DEVCLASS_GAMECTRL,
                    enum_devices_cb,
                    vec_ptr,
                    DIEDFL_ATTACHEDONLY,
                )
            };
            if hr < 0 {
                return Err(DirectInputError::new("IDirectInput8W::EnumDevices", hr));
            }
        }

        let mut devices = Vec::with_capacity(raw_instances.len());
        for inst in raw_instances {
            let instance_guid = DeviceGuid(inst.guidInstance);
            let product_guid = DeviceGuid(inst.guidProduct);
            let (vid, pid) = product_guid.vid_pid();
            let instance_name = from_wide_null(&inst.tszInstanceName);
            let product_name = from_wide_null(&inst.tszProductName);

            let (button_count, axis_count, pov_count, supports_ff) = if query_caps {
                match self.open_device(instance_guid) {
                    Ok(dev) => match dev.capabilities() {
                        Ok(caps) => (
                            caps.buttons.min(u8::MAX as u32) as u8,
                            caps.axes.min(u8::MAX as u32) as u8,
                            caps.povs.min(u8::MAX as u32) as u8,
                            caps.supports_ff,
                        ),
                        Err(_) => (0, 0, 0, false),
                    },
                    Err(_) => (0, 0, 0, false),
                }
            } else {
                (0, 0, 0, false)
            };

            devices.push(EnumeratedDevice {
                instance_guid,
                product_guid,
                instance_name,
                product_name,
                vid,
                pid,
                dev_type: inst.dwDevType,
                button_count,
                axis_count,
                pov_count,
                supports_ff,
            });
        }

        Ok(devices)
    }

    pub fn open_device(
        &self,
        instance_guid: DeviceGuid,
    ) -> Result<DirectInputDevice, DirectInputError> {
        let _guard = DINPUT_COM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut dev_ptr: *mut IDirectInputDevice8W = std::ptr::null_mut();
        // SAFETY: `self.ptr` is a valid `IDirectInput8W`; `CreateDevice` populates `dev_ptr`.
        let hr = unsafe {
            ((*(*self.ptr).lp_vtbl).CreateDevice)(
                self.ptr,
                &instance_guid.0,
                &mut dev_ptr,
                std::ptr::null_mut(),
            )
        };
        if hr < 0 || dev_ptr.is_null() {
            return Err(DirectInputError::new("IDirectInput8W::CreateDevice", hr));
        }

        let device = DirectInputDevice {
            ptr: dev_ptr,
            _not_send: PhantomData,
        };
        device.set_joystate2_data_format()?;
        Ok(device)
    }
}

impl Drop for DirectInput8 {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            let _guard = DINPUT_COM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            // SAFETY: `self.ptr` is an owned COM `IDirectInput8W` interface released once on drop.
            unsafe {
                ((*(*self.ptr).lp_vtbl).Release)(self.ptr);
            }
            self.ptr = std::ptr::null_mut();
        }
    }
}

/// Safe wrapper over `IDirectInputDevice8W`. Confined to the creating thread (`!Send`, `!Sync`).
pub struct DirectInputDevice {
    ptr: *mut IDirectInputDevice8W,
    _not_send: PhantomData<*mut ()>,
}

impl DirectInputDevice {
    fn set_joystate2_data_format(&self) -> Result<(), DirectInputError> {
        let mut objects = build_joystate2_objects();
        let format = DIDATAFORMAT {
            dwSize: size_of::<DIDATAFORMAT>() as DWORD,
            dwObjSize: size_of::<DIOBJECTDATAFORMAT>() as DWORD,
            dwFlags: DIDF_ABSAXIS,
            dwDataSize: size_of::<DIJOYSTATE2>() as DWORD,
            dwNumObjs: objects.len() as DWORD,
            rgodf: objects.as_mut_ptr(),
        };

        // SAFETY: `format` and `objects` stay valid and pinned on the stack for the duration of `SetDataFormat`.
        let hr = unsafe { ((*(*self.ptr).lp_vtbl).SetDataFormat)(self.ptr, &format) };
        if hr < 0 {
            return Err(DirectInputError::new(
                "IDirectInputDevice8W::SetDataFormat",
                hr,
            ));
        }
        Ok(())
    }

    pub fn capabilities(&self) -> Result<DeviceCapabilities, DirectInputError> {
        let mut caps = DIDEVCAPS {
            dwSize: size_of::<DIDEVCAPS>() as DWORD,
            ..Default::default()
        };
        // SAFETY: `caps` has valid `dwSize` and is valid for the duration of `GetCapabilities`.
        let hr = unsafe { ((*(*self.ptr).lp_vtbl).GetCapabilities)(self.ptr, &mut caps) };
        if hr < 0 {
            return Err(DirectInputError::new(
                "IDirectInputDevice8W::GetCapabilities",
                hr,
            ));
        }
        Ok(DeviceCapabilities {
            axes: caps.dwAxes,
            buttons: caps.dwButtons,
            povs: caps.dwPOVs,
            supports_ff: (caps.dwFlags & DIDC_FORCEFEEDBACK) != 0,
        })
    }

    pub fn set_cooperative_level(
        &self,
        window: Option<&WindowHandle>,
        flags: u32,
    ) -> Result<(), DirectInputError> {
        let hwnd = window.map_or(std::ptr::null_mut(), WindowHandle::raw_hwnd);
        // SAFETY: `self.ptr` is valid and `hwnd` is either null or the UI window handle.
        let hr = unsafe { ((*(*self.ptr).lp_vtbl).SetCooperativeLevel)(self.ptr, hwnd, flags) };
        if hr < 0 {
            return Err(DirectInputError::new(
                "IDirectInputDevice8W::SetCooperativeLevel",
                hr,
            ));
        }
        Ok(())
    }

    pub fn set_axis_range(&self, min: i32, max: i32) -> Result<(), DirectInputError> {
        let prop = DIPROPRANGE {
            diph: DIPROPHEADER {
                dwSize: size_of::<DIPROPRANGE>() as DWORD,
                dwHeaderSize: size_of::<DIPROPHEADER>() as DWORD,
                dwObj: 0,
                dwHow: DIPH_DEVICE,
            },
            lMin: min,
            lMax: max,
        };
        // SAFETY: `DIPROPRANGE` starts with `DIPROPHEADER` and has exact `dwSize`/`dwHeaderSize`.
        let hr =
            unsafe { ((*(*self.ptr).lp_vtbl).SetProperty)(self.ptr, DIPROP_RANGE, &prop.diph) };
        if hr < 0 {
            return Err(DirectInputError::new(
                "IDirectInputDevice8W::SetProperty(DIPROP_RANGE)",
                hr,
            ));
        }
        Ok(())
    }

    pub fn get_axis_range(&self) -> Result<(i32, i32), DirectInputError> {
        let mut prop = DIPROPRANGE {
            diph: DIPROPHEADER {
                dwSize: size_of::<DIPROPRANGE>() as DWORD,
                dwHeaderSize: size_of::<DIPROPHEADER>() as DWORD,
                dwObj: 0,
                dwHow: DIPH_DEVICE,
            },
            lMin: 0,
            lMax: 0,
        };
        // SAFETY: `DIPROPRANGE` starts with `DIPROPHEADER` and `GetProperty` writes `lMin`/`lMax`.
        let hr =
            unsafe { ((*(*self.ptr).lp_vtbl).GetProperty)(self.ptr, DIPROP_RANGE, &mut prop.diph) };
        if hr < 0 {
            return Err(DirectInputError::new(
                "IDirectInputDevice8W::GetProperty(DIPROP_RANGE)",
                hr,
            ));
        }
        Ok((prop.lMin, prop.lMax))
    }

    pub fn set_deadzone(&self, raw_deadzone: u32) -> Result<(), DirectInputError> {
        let prop = DIPROPDWORD {
            diph: DIPROPHEADER {
                dwSize: size_of::<DIPROPDWORD>() as DWORD,
                dwHeaderSize: size_of::<DIPROPHEADER>() as DWORD,
                dwObj: 0,
                dwHow: DIPH_DEVICE,
            },
            dwData: raw_deadzone.min(10_000),
        };
        // SAFETY: `DIPROPDWORD` starts with `DIPROPHEADER` and has exact `dwSize`/`dwHeaderSize`.
        let hr =
            unsafe { ((*(*self.ptr).lp_vtbl).SetProperty)(self.ptr, DIPROP_DEADZONE, &prop.diph) };
        if hr < 0 {
            return Err(DirectInputError::new(
                "IDirectInputDevice8W::SetProperty(DIPROP_DEADZONE)",
                hr,
            ));
        }
        Ok(())
    }

    pub fn acquire(&self) -> Result<(), DirectInputError> {
        // SAFETY: `self.ptr` is a valid `IDirectInputDevice8W`.
        let hr = unsafe { ((*(*self.ptr).lp_vtbl).Acquire)(self.ptr) };
        if hr < 0 {
            return Err(DirectInputError::new("IDirectInputDevice8W::Acquire", hr));
        }
        Ok(())
    }

    pub fn unacquire(&self) -> Result<(), DirectInputError> {
        // SAFETY: `self.ptr` is a valid `IDirectInputDevice8W`.
        let hr = unsafe { ((*(*self.ptr).lp_vtbl).Unacquire)(self.ptr) };
        if hr < 0 {
            return Err(DirectInputError::new("IDirectInputDevice8W::Unacquire", hr));
        }
        Ok(())
    }

    pub fn poll_state(&self) -> Result<RawJoyState2, DirectInputError> {
        // SAFETY: `self.ptr` is a valid `IDirectInputDevice8W`.
        let mut hr = unsafe { ((*(*self.ptr).lp_vtbl).Poll)(self.ptr) };
        if hr == DIERR_INPUTLOST || hr == DIERR_NOTACQUIRED {
            self.acquire()?;
            // SAFETY: Retry `Poll` once after re-acquiring the device.
            hr = unsafe { ((*(*self.ptr).lp_vtbl).Poll)(self.ptr) };
        }
        if hr < 0 {
            return Err(DirectInputError::new("IDirectInputDevice8W::Poll", hr));
        }

        // SAFETY: `DIJOYSTATE2` is a plain C struct immediately overwritten by `GetDeviceState`.
        let mut raw: DIJOYSTATE2 = unsafe { std::mem::zeroed() };
        // SAFETY: Passes exact byte size of `DIJOYSTATE2` and valid out-pointer.
        let mut state_hr = unsafe {
            ((*(*self.ptr).lp_vtbl).GetDeviceState)(
                self.ptr,
                size_of::<DIJOYSTATE2>() as DWORD,
                (&raw mut raw).cast::<c_void>(),
            )
        };
        if state_hr == DIERR_INPUTLOST || state_hr == DIERR_NOTACQUIRED {
            self.acquire()?;
            // SAFETY: Poll and retry `GetDeviceState` after re-acquire.
            let _ = unsafe { ((*(*self.ptr).lp_vtbl).Poll)(self.ptr) };
            // SAFETY: Same valid `DIJOYSTATE2` out-pointer.
            state_hr = unsafe {
                ((*(*self.ptr).lp_vtbl).GetDeviceState)(
                    self.ptr,
                    size_of::<DIJOYSTATE2>() as DWORD,
                    (&raw mut raw).cast::<c_void>(),
                )
            };
        }
        if state_hr < 0 {
            return Err(DirectInputError::new(
                "IDirectInputDevice8W::GetDeviceState",
                state_hr,
            ));
        }

        let mut out = RawJoyState2 {
            axes: [
                raw.lX,
                raw.lY,
                raw.lZ,
                raw.lRx,
                raw.lRy,
                raw.lRz,
                raw.rglSlider[0],
                raw.rglSlider[1],
            ],
            povs: [-1; 4],
            buttons: [false; 128],
        };

        for (dst, &src) in out.povs.iter_mut().zip(raw.rgdwPOV.iter()) {
            *dst = if (src & 0xFFFF) == 0xFFFF || src >= 36_000 {
                -1
            } else {
                src as i32
            };
        }

        for (dst, &src) in out.buttons.iter_mut().zip(raw.rgbButtons.iter()) {
            *dst = (src & 0x80) != 0;
        }

        Ok(out)
    }

    pub fn create_rumble_effect(&self) -> Result<DirectInputEffect, DirectInputError> {
        let mut ff_axes: Vec<DWORD> = Vec::new();
        // SAFETY: `ff_axes` lives on the stack across `EnumObjects` and collects actuator axis offsets.
        let _ = unsafe {
            ((*(*self.ptr).lp_vtbl).EnumObjects)(
                self.ptr,
                enum_ff_axes_cb,
                (&raw mut ff_axes).cast::<c_void>(),
                DIDFT_AXIS,
            )
        };
        let mut axis_ofs = ff_axes.first().copied().unwrap_or(0);
        let mut dir: LONG = 0;

        // Best-effort disable auto-center spring for clean rumble.
        let auto_prop = DIPROPDWORD {
            diph: DIPROPHEADER {
                dwSize: size_of::<DIPROPDWORD>() as DWORD,
                dwHeaderSize: size_of::<DIPROPHEADER>() as DWORD,
                dwObj: 0,
                dwHow: DIPH_DEVICE,
            },
            dwData: 0,
        };
        // SAFETY: `DIPROPDWORD` starts with `DIPROPHEADER` and has exact `dwSize`/`dwHeaderSize`.
        let _ = unsafe {
            ((*(*self.ptr).lp_vtbl).SetProperty)(self.ptr, DIPROP_AUTOCENTER, &auto_prop.diph)
        };

        let mut const_force = DICONSTANTFORCE {
            lMagnitude: DI_FFNOMINALMAX as LONG,
        };
        let mut eff = DIEFFECT {
            dwSize: size_of::<DIEFFECT>() as DWORD,
            dwFlags: DIEFF_CARTESIAN | DIEFF_OBJECTOFFSETS,
            dwDuration: 0xFFFF_FFFF,
            dwSamplePeriod: 0,
            dwGain: 0,
            dwTriggerButton: DIEB_NOTRIGGER,
            dwTriggerRepeatInterval: 0,
            cAxes: 1,
            rgdwAxes: &raw mut axis_ofs,
            rglDirection: &raw mut dir,
            lpEnvelope: std::ptr::null_mut(),
            cbTypeSpecificParams: size_of::<DICONSTANTFORCE>() as DWORD,
            lpvTypeSpecificParams: (&raw mut const_force).cast::<c_void>(),
            dwStartDelay: 0,
        };

        let mut eff_ptr: *mut IDirectInputEffect = std::ptr::null_mut();
        // SAFETY: `eff` and its pointed-to buffers stay valid for `CreateEffect`.
        let mut hr = unsafe {
            ((*(*self.ptr).lp_vtbl).CreateEffect)(
                self.ptr,
                &GUID_CONSTANT_FORCE,
                &eff,
                &mut eff_ptr,
                std::ptr::null_mut(),
            )
        };
        if hr < 0 || eff_ptr.is_null() {
            let mut periodic = DIPERIODIC {
                dwMagnitude: DI_FFNOMINALMAX,
                lOffset: 0,
                dwPhase: 0,
                dwPeriod: 50_000,
            };
            eff.cbTypeSpecificParams = size_of::<DIPERIODIC>() as DWORD;
            eff.lpvTypeSpecificParams = (&raw mut periodic).cast::<c_void>();
            // SAFETY: Fallback to `GUID_SINE` with valid `DIPERIODIC` parameters.
            hr = unsafe {
                ((*(*self.ptr).lp_vtbl).CreateEffect)(
                    self.ptr,
                    &GUID_SINE,
                    &eff,
                    &mut eff_ptr,
                    std::ptr::null_mut(),
                )
            };
        }

        if hr < 0 || eff_ptr.is_null() {
            return Err(DirectInputError::new(
                "IDirectInputDevice8W::CreateEffect",
                hr,
            ));
        }

        Ok(DirectInputEffect {
            ptr: eff_ptr,
            _not_send: PhantomData,
        })
    }
}

pub const fn scale_rumble_to_gain(left: u16, right: u16) -> u32 {
    let peak = if left > right { left } else { right } as u32;
    if peak == 0 {
        return 0;
    }
    ((peak * DI_FFNOMINALMAX) + 32_767) / 65_535
}

/// Safe wrapper over `IDirectInputEffect`. Confined to the creating thread (`!Send`, `!Sync`).
pub struct DirectInputEffect {
    ptr: *mut IDirectInputEffect,
    _not_send: PhantomData<*mut ()>,
}

impl DirectInputEffect {
    pub fn set_intensity(&self, left: u16, right: u16) -> Result<(), DirectInputError> {
        let gain = scale_rumble_to_gain(left, right);
        if gain == 0 {
            // SAFETY: `self.ptr` is a valid `IDirectInputEffect`.
            let hr = unsafe { ((*(*self.ptr).lp_vtbl).Stop)(self.ptr) };
            if hr < 0 && hr != DIERR_NOTACQUIRED {
                return Err(DirectInputError::new("IDirectInputEffect::Stop", hr));
            }
            return Ok(());
        }

        let eff = DIEFFECT {
            dwSize: size_of::<DIEFFECT>() as DWORD,
            dwFlags: DIEFF_CARTESIAN | DIEFF_OBJECTOFFSETS,
            dwDuration: 0xFFFF_FFFF,
            dwSamplePeriod: 0,
            dwGain: gain,
            dwTriggerButton: DIEB_NOTRIGGER,
            dwTriggerRepeatInterval: 0,
            cAxes: 0,
            rgdwAxes: std::ptr::null_mut(),
            rglDirection: std::ptr::null_mut(),
            lpEnvelope: std::ptr::null_mut(),
            cbTypeSpecificParams: 0,
            lpvTypeSpecificParams: std::ptr::null_mut(),
            dwStartDelay: 0,
        };
        // SAFETY: `eff` is valid for `SetParameters`; `DIEP_GAIN | DIEP_START` only reads `dwGain`.
        let hr = unsafe {
            ((*(*self.ptr).lp_vtbl).SetParameters)(self.ptr, &eff, DIEP_GAIN | DIEP_START)
        };
        if hr < 0 {
            return Err(DirectInputError::new(
                "IDirectInputEffect::SetParameters",
                hr,
            ));
        }
        Ok(())
    }
}

impl Drop for DirectInputEffect {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            // SAFETY: Stops, unloads, and releases the owned COM `IDirectInputEffect`.
            unsafe {
                let _ = ((*(*self.ptr).lp_vtbl).Stop)(self.ptr);
                let _ = ((*(*self.ptr).lp_vtbl).Unload)(self.ptr);
                ((*(*self.ptr).lp_vtbl).Release)(self.ptr);
            }
            self.ptr = std::ptr::null_mut();
        }
    }
}

unsafe extern "system" fn enum_ff_axes_cb(
    lpddoi: *const DIDEVICEOBJECTINSTANCEW,
    pv_ref: *mut c_void,
) -> BOOL {
    if lpddoi.is_null() || pv_ref.is_null() {
        return DIENUM_CONTINUE;
    }
    // SAFETY: DirectInput guarantees `lpddoi` and `pv_ref` (`&mut Vec<DWORD>`) are valid.
    unsafe {
        let obj = &*lpddoi;
        if (obj.dwFlags & DIDOI_FFACTUATOR) != 0 {
            let out = &mut *(pv_ref.cast::<Vec<DWORD>>());
            out.push(obj.dwOfs);
        }
    }
    DIENUM_CONTINUE
}

impl Drop for DirectInputDevice {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            let _guard = DINPUT_COM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            // SAFETY: `self.ptr` is an owned `IDirectInputDevice8W`; unacquire best-effort before `Release`.
            unsafe {
                let _ = ((*(*self.ptr).lp_vtbl).Unacquire)(self.ptr);
                ((*(*self.ptr).lp_vtbl).Release)(self.ptr);
            }
            self.ptr = std::ptr::null_mut();
        }
    }
}

unsafe extern "system" fn enum_devices_cb(
    lpddi: *const DIDEVICEINSTANCEW,
    pv_ref: *mut c_void,
) -> BOOL {
    if lpddi.is_null() || pv_ref.is_null() {
        return DIENUM_CONTINUE;
    }
    // SAFETY: DirectInput guarantees `lpddi` points to a valid `DIDEVICEINSTANCEW` and `pv_ref` is `&mut Vec<DIDEVICEINSTANCEW>`.
    unsafe {
        let out = &mut *(pv_ref.cast::<Vec<DIDEVICEINSTANCEW>>());
        out.push(*lpddi);
    }
    DIENUM_CONTINUE
}

fn build_joystate2_objects() -> Vec<DIOBJECTDATAFORMAT> {
    let mut objs = Vec::with_capacity(140);
    let axis_defs: [(&'static GUID, usize); 8] = [
        (&GUID_XAXIS, std::mem::offset_of!(DIJOYSTATE2, lX)),
        (&GUID_YAXIS, std::mem::offset_of!(DIJOYSTATE2, lY)),
        (&GUID_ZAXIS, std::mem::offset_of!(DIJOYSTATE2, lZ)),
        (&GUID_RXAXIS, std::mem::offset_of!(DIJOYSTATE2, lRx)),
        (&GUID_RYAXIS, std::mem::offset_of!(DIJOYSTATE2, lRy)),
        (&GUID_RZAXIS, std::mem::offset_of!(DIJOYSTATE2, lRz)),
        (&GUID_SLIDER, std::mem::offset_of!(DIJOYSTATE2, rglSlider)),
        (
            &GUID_SLIDER,
            std::mem::offset_of!(DIJOYSTATE2, rglSlider) + size_of::<LONG>(),
        ),
    ];

    for (guid, ofs) in axis_defs {
        objs.push(DIOBJECTDATAFORMAT {
            pguid: guid,
            dwOfs: ofs as DWORD,
            dwType: DIDFT_AXIS | DIDFT_ANYINSTANCE | DIDFT_OPTIONAL,
            dwFlags: 0,
        });
    }

    let pov_base = std::mem::offset_of!(DIJOYSTATE2, rgdwPOV);
    for i in 0..4 {
        objs.push(DIOBJECTDATAFORMAT {
            pguid: &GUID_POV,
            dwOfs: (pov_base + i * size_of::<DWORD>()) as DWORD,
            dwType: DIDFT_POV | DIDFT_ANYINSTANCE | DIDFT_OPTIONAL,
            dwFlags: 0,
        });
    }

    let btn_base = std::mem::offset_of!(DIJOYSTATE2, rgbButtons);
    for i in 0..128 {
        objs.push(DIOBJECTDATAFORMAT {
            pguid: &GUID_BUTTON,
            dwOfs: (btn_base + i) as DWORD,
            dwType: DIDFT_BUTTON | DIDFT_ANYINSTANCE | DIDFT_OPTIONAL,
            dwFlags: 0,
        });
    }

    objs
}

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
