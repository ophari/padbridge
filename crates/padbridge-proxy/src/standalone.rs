#![allow(non_camel_case_types, non_snake_case, clippy::upper_case_acronyms)]

use std::ffi::c_void;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use padbridge_core::config::parse_profile_file;
use padbridge_core::mapping::{MappingProfile, map_input};
use padbridge_core::state::{DeviceInfo, DeviceStatus, RawInputState};
use padbridge_xinput::{XInputGamepad, XInputState};

use crate::forward::own_module_path;
use crate::raw::{
    BOOL, BYTE, DWORD, FreeLibrary, GUID, GetModuleHandleW, GetProcAddress, HINSTANCE, HMODULE,
    HRESULT, HWND, LONG, LoadLibraryW, MAX_PATH, ULONG, WORD, from_wide_null, to_wide_null,
};

const DIRECTINPUT_VERSION: DWORD = 0x0800;
const DI8DEVCLASS_GAMECTRL: DWORD = 4;
const DIEDFL_ATTACHEDONLY: DWORD = 0x0000_0001;
const DIENUM_CONTINUE: BOOL = 1;
const DISCL_NONEXCLUSIVE: DWORD = 0x0000_0002;
const DISCL_BACKGROUND: DWORD = 0x0000_0008;
const DIDF_ABSAXIS: DWORD = 0x0000_0001;
const DIDFT_AXIS: DWORD = 0x0000_0003;
const DIDFT_BUTTON: DWORD = 0x0000_000C;
const DIDFT_POV: DWORD = 0x0000_0010;
const DIDFT_ANYINSTANCE: DWORD = 0x00FF_FF00;
const DIDFT_OPTIONAL: DWORD = 0x8000_0000;
const DIPH_DEVICE: DWORD = 0;
const DIPROP_RANGE: *const GUID = std::ptr::without_provenance(4);
const DIPROP_DEADZONE: *const GUID = std::ptr::without_provenance(5);
const DIERR_INPUTLOST: HRESULT = 0x8007_001Eu32 as HRESULT;
const DIERR_NOTACQUIRED: HRESULT = 0x8007_000Cu32 as HRESULT;
const MAX_SLOTS: usize = 4;

const IID_IDIRECTINPUT8W: GUID = GUID {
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

const GUID_XAXIS: GUID = dinput_std_guid(0xA36D_02E0);
const GUID_YAXIS: GUID = dinput_std_guid(0xA36D_02E1);
const GUID_ZAXIS: GUID = dinput_std_guid(0xA36D_02E2);
const GUID_RXAXIS: GUID = dinput_std_guid(0xA36D_02F4);
const GUID_RYAXIS: GUID = dinput_std_guid(0xA36D_02F5);
const GUID_RZAXIS: GUID = dinput_std_guid(0xA36D_02E3);
const GUID_SLIDER: GUID = dinput_std_guid(0xA36D_02E4);
const GUID_BUTTON: GUID = dinput_std_guid(0xA36D_02F0);
const GUID_POV: GUID = dinput_std_guid(0xA36D_02F2);

#[repr(C)]
#[derive(Copy, Clone)]
struct DIDEVICEINSTANCEW {
    dwSize: DWORD,
    guidInstance: GUID,
    guidProduct: GUID,
    dwDevType: DWORD,
    tszInstanceName: [u16; MAX_PATH],
    tszProductName: [u16; MAX_PATH],
    guidFFDriver: GUID,
    wUsagePage: WORD,
    wUsage: WORD,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct DIJOYSTATE2 {
    lX: LONG,
    lY: LONG,
    lZ: LONG,
    lRx: LONG,
    lRy: LONG,
    lRz: LONG,
    rglSlider: [LONG; 2],
    rgdwPOV: [DWORD; 4],
    rgbButtons: [BYTE; 128],
    _extra: [LONG; 24],
}

#[repr(C)]
#[derive(Copy, Clone)]
struct DIOBJECTDATAFORMAT {
    pguid: *const GUID,
    dwOfs: DWORD,
    dwType: DWORD,
    dwFlags: DWORD,
}

#[repr(C)]
struct DIDATAFORMAT {
    dwSize: DWORD,
    dwObjSize: DWORD,
    dwFlags: DWORD,
    dwDataSize: DWORD,
    dwNumObjs: DWORD,
    rgodf: *mut DIOBJECTDATAFORMAT,
}

#[repr(C)]
struct DIPROPHEADER {
    dwSize: DWORD,
    dwHeaderSize: DWORD,
    dwObj: DWORD,
    dwHow: DWORD,
}

#[repr(C)]
struct DIPROPRANGE {
    diph: DIPROPHEADER,
    lMin: LONG,
    lMax: LONG,
}

#[repr(C)]
struct DIPROPDWORD {
    diph: DIPROPHEADER,
    dwData: DWORD,
}

type DirectInput8CreateFn = unsafe extern "system" fn(
    HINSTANCE,
    DWORD,
    *const GUID,
    *mut *mut c_void,
    *mut c_void,
) -> HRESULT;
type EnumDevicesCb = unsafe extern "system" fn(*const DIDEVICEINSTANCEW, *mut c_void) -> BOOL;

#[repr(C)]
struct IDirectInput8W {
    lp_vtbl: *const IDirectInput8WVtbl,
}

#[repr(C)]
struct IDirectInput8WVtbl {
    _query: *const c_void,
    _add_ref: *const c_void,
    release: unsafe extern "system" fn(*mut IDirectInput8W) -> ULONG,
    create_device: unsafe extern "system" fn(
        *mut IDirectInput8W,
        *const GUID,
        *mut *mut IDirectInputDevice8W,
        *mut c_void,
    ) -> HRESULT,
    enum_devices: unsafe extern "system" fn(
        *mut IDirectInput8W,
        DWORD,
        EnumDevicesCb,
        *mut c_void,
        DWORD,
    ) -> HRESULT,
}

#[repr(C)]
struct IDirectInputDevice8W {
    lp_vtbl: *const IDirectInputDevice8WVtbl,
}

#[repr(C)]
struct IDirectInputDevice8WVtbl {
    _query: *const c_void,
    _add_ref: *const c_void,
    release: unsafe extern "system" fn(*mut IDirectInputDevice8W) -> ULONG,
    _get_caps: *const c_void,
    _enum_objects: *const c_void,
    _get_prop: *const c_void,
    set_property: unsafe extern "system" fn(
        *mut IDirectInputDevice8W,
        *const GUID,
        *const DIPROPHEADER,
    ) -> HRESULT,
    acquire: unsafe extern "system" fn(*mut IDirectInputDevice8W) -> HRESULT,
    unacquire: unsafe extern "system" fn(*mut IDirectInputDevice8W) -> HRESULT,
    get_device_state:
        unsafe extern "system" fn(*mut IDirectInputDevice8W, DWORD, *mut c_void) -> HRESULT,
    _get_device_data: *const c_void,
    set_data_format:
        unsafe extern "system" fn(*mut IDirectInputDevice8W, *const DIDATAFORMAT) -> HRESULT,
    _set_event: *const c_void,
    set_cooperative_level:
        unsafe extern "system" fn(*mut IDirectInputDevice8W, HWND, DWORD) -> HRESULT,
    _rest: [*const c_void; 11],
    poll: unsafe extern "system" fn(*mut IDirectInputDevice8W) -> HRESULT,
}

struct StandaloneSlot {
    dev: *mut IDirectInputDevice8W,
    profile: MappingProfile,
    packet_number: u32,
    last_gamepad: XInputGamepad,
}

struct StandaloneContext {
    module: HMODULE,
    di: *mut IDirectInput8W,
    slots: Vec<StandaloneSlot>,
}

// SAFETY: Standalone DirectInput device handles are guarded by a `Mutex` and never aliased.
unsafe impl Send for StandaloneContext {}

impl Drop for StandaloneContext {
    fn drop(&mut self) {
        // SAFETY: Releases owned DirectInput devices, DirectInput8 object, and `dinput8.dll`.
        unsafe {
            for s in &self.slots {
                if !s.dev.is_null() {
                    let _ = ((*(*s.dev).lp_vtbl).unacquire)(s.dev);
                    ((*(*s.dev).lp_vtbl).release)(s.dev);
                }
            }
            if !self.di.is_null() {
                ((*(*self.di).lp_vtbl).release)(self.di);
            }
            if !self.module.is_null() {
                FreeLibrary(self.module);
            }
        }
    }
}

static STANDALONE: OnceLock<Mutex<Option<StandaloneContext>>> = OnceLock::new();

fn find_local_profile(self_module: HMODULE) -> Option<MappingProfile> {
    let dll_path = own_module_path(self_module)?;
    let dir = dll_path.parent()?;
    let preferred = dir.join("padbridge.padbridge");
    if preferred.is_file()
        && let Ok(p) = parse_profile_file(&preferred)
    {
        return Some(p);
    }
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p: PathBuf = entry.path();
        if p.extension().and_then(|s| s.to_str()) == Some("padbridge")
            && let Ok(profile) = parse_profile_file(&p)
        {
            return Some(profile);
        }
    }
    None
}

unsafe extern "system" fn enum_all_cb(
    lpddi: *const DIDEVICEINSTANCEW,
    pv_ref: *mut c_void,
) -> BOOL {
    if lpddi.is_null() || pv_ref.is_null() {
        return DIENUM_CONTINUE;
    }
    // SAFETY: `lpddi` is provided by DirectInput and `pv_ref` points to `Vec<DIDEVICEINSTANCEW>`.
    unsafe {
        let out = &mut *pv_ref.cast::<Vec<DIDEVICEINSTANCEW>>();
        out.push(*lpddi);
    }
    DIENUM_CONTINUE
}

fn build_objects() -> Vec<DIOBJECTDATAFORMAT> {
    let mut objs = Vec::with_capacity(140);
    let axes: [(&'static GUID, usize); 8] = [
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
    for (guid, ofs) in axes {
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

fn configure_standalone_device(
    dev: *mut IDirectInputDevice8W,
    objects: &mut [DIOBJECTDATAFORMAT],
) -> bool {
    let fmt = DIDATAFORMAT {
        dwSize: size_of::<DIDATAFORMAT>() as DWORD,
        dwObjSize: size_of::<DIOBJECTDATAFORMAT>() as DWORD,
        dwFlags: DIDF_ABSAXIS,
        dwDataSize: size_of::<DIJOYSTATE2>() as DWORD,
        dwNumObjs: objects.len() as DWORD,
        rgodf: objects.as_mut_ptr(),
    };
    let range_prop = DIPROPRANGE {
        diph: DIPROPHEADER {
            dwSize: size_of::<DIPROPRANGE>() as DWORD,
            dwHeaderSize: size_of::<DIPROPHEADER>() as DWORD,
            dwObj: 0,
            dwHow: DIPH_DEVICE,
        },
        lMin: -32768,
        lMax: 32767,
    };
    let dz_prop = DIPROPDWORD {
        diph: DIPROPHEADER {
            dwSize: size_of::<DIPROPDWORD>() as DWORD,
            dwHeaderSize: size_of::<DIPROPHEADER>() as DWORD,
            dwObj: 0,
            dwHow: DIPH_DEVICE,
        },
        dwData: 0,
    };
    // SAFETY: Configures `DIJOYSTATE2` format, -32768..32767 range, zero driver deadzone, non-exclusive background mode, and acquires device.
    unsafe {
        let df = ((*(*dev).lp_vtbl).set_data_format)(dev, &fmt);
        if df < 0 {
            return false;
        }
        let _ = ((*(*dev).lp_vtbl).set_cooperative_level)(
            dev,
            std::ptr::null_mut(),
            DISCL_NONEXCLUSIVE | DISCL_BACKGROUND,
        );
        let _ = ((*(*dev).lp_vtbl).set_property)(dev, DIPROP_DEADZONE, &dz_prop.diph);
        let _ = ((*(*dev).lp_vtbl).set_property)(dev, DIPROP_RANGE, &range_prop.diph);
        let _ = ((*(*dev).lp_vtbl).acquire)(dev);
        true
    }
}

fn init_standalone(self_module: HMODULE) -> Option<StandaloneContext> {
    let local_profile = find_local_profile(self_module)?;
    let dll_name = to_wide_null("dinput8.dll");
    // SAFETY: Loads system `dinput8.dll` for standalone fallback mode.
    let module = unsafe { LoadLibraryW(dll_name.as_ptr()) };
    if module.is_null() {
        return None;
    }

    // SAFETY: Looks up `DirectInput8Create` export.
    let proc = unsafe { GetProcAddress(module, c"DirectInput8Create".as_ptr().cast::<u8>()) };
    if proc.is_null() {
        // SAFETY: Free `module` on failure.
        unsafe {
            FreeLibrary(module);
        }
        return None;
    }
    // SAFETY: `DirectInput8Create` matches `DirectInput8CreateFn`.
    let create_fn: DirectInput8CreateFn = unsafe { std::mem::transmute(proc) };
    // SAFETY: Gets host process module handle.
    let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
    let mut raw_di: *mut c_void = std::ptr::null_mut();
    // SAFETY: Calls `DirectInput8Create`.
    let hr = unsafe {
        create_fn(
            hinst,
            DIRECTINPUT_VERSION,
            &IID_IDIRECTINPUT8W,
            &mut raw_di,
            std::ptr::null_mut(),
        )
    };
    if hr < 0 || raw_di.is_null() {
        // SAFETY: Free `module` on failure.
        unsafe {
            FreeLibrary(module);
        }
        return None;
    }

    let di = raw_di.cast::<IDirectInput8W>();
    let mut found: Vec<DIDEVICEINSTANCEW> = Vec::new();
    // SAFETY: Enumerates attached game controllers.
    let enum_hr = unsafe {
        ((*(*di).lp_vtbl).enum_devices)(
            di,
            DI8DEVCLASS_GAMECTRL,
            enum_all_cb,
            (&raw mut found).cast::<c_void>(),
            DIEDFL_ATTACHEDONLY,
        )
    };
    if enum_hr < 0 || found.is_empty() {
        // SAFETY: Cleanup `di` and `module`.
        unsafe {
            ((*(*di).lp_vtbl).release)(di);
            FreeLibrary(module);
        }
        return None;
    }

    let mut objects = build_objects();
    let mut slots = Vec::with_capacity(found.len().min(MAX_SLOTS));
    for inst in found.into_iter().take(MAX_SLOTS) {
        let mut dev: *mut IDirectInputDevice8W = std::ptr::null_mut();
        // SAFETY: Creates `IDirectInputDevice8W` for each attached controller.
        let cr = unsafe {
            ((*(*di).lp_vtbl).create_device)(di, &inst.guidInstance, &mut dev, std::ptr::null_mut())
        };
        if cr < 0 || dev.is_null() {
            continue;
        }
        if !configure_standalone_device(dev, &mut objects) {
            // SAFETY: Cleanup failed device handle.
            unsafe {
                ((*(*dev).lp_vtbl).release)(dev);
            }
            continue;
        }
        let pid = ((inst.guidProduct.data1 >> 16) & 0xFFFF) as u16;
        let vid = (inst.guidProduct.data1 & 0xFFFF) as u16;
        let name = from_wide_null(&inst.tszInstanceName);
        let profile = if (local_profile.device_vid == 0 && local_profile.device_pid == 0)
            || (local_profile.device_vid == vid && local_profile.device_pid == pid)
        {
            local_profile.clone()
        } else {
            MappingProfile::for_device(&DeviceInfo {
                id: String::new(),
                name,
                vid,
                pid,
                guid: String::new(),
                button_count: 12,
                axis_count: 4,
                pov_count: 1,
                supports_ff: false,
                status: DeviceStatus::Connected,
            })
        };
        slots.push(StandaloneSlot {
            dev,
            profile,
            packet_number: 0,
            last_gamepad: XInputGamepad::default(),
        });
    }

    if slots.is_empty() {
        // SAFETY: Cleanup `di` and `module` when no device opened.
        unsafe {
            ((*(*di).lp_vtbl).release)(di);
            FreeLibrary(module);
        }
        return None;
    }

    Some(StandaloneContext { module, di, slots })
}

pub fn read_standalone_slot(self_module: HMODULE, slot_index: usize) -> Option<XInputState> {
    if slot_index >= MAX_SLOTS {
        return None;
    }
    let lock = STANDALONE.get_or_init(|| Mutex::new(init_standalone(self_module)));
    let mut guard = lock.lock().ok()?;
    let ctx = guard.as_mut()?;
    let slot = ctx.slots.get_mut(slot_index)?;

    // SAFETY: `slot.dev` is a valid acquired `IDirectInputDevice8W`.
    let mut hr = unsafe { ((*(*slot.dev).lp_vtbl).poll)(slot.dev) };
    if hr == DIERR_INPUTLOST || hr == DIERR_NOTACQUIRED {
        // SAFETY: Re-acquire and re-poll.
        unsafe {
            let _ = ((*(*slot.dev).lp_vtbl).acquire)(slot.dev);
            hr = ((*(*slot.dev).lp_vtbl).poll)(slot.dev);
        }
    }
    if hr < 0 {
        return None;
    }

    // SAFETY: `DIJOYSTATE2` is zeroed and immediately overwritten by `GetDeviceState`.
    let mut joy: DIJOYSTATE2 = unsafe { std::mem::zeroed() };
    // SAFETY: Passes valid size and pointer.
    let gds = unsafe {
        ((*(*slot.dev).lp_vtbl).get_device_state)(
            slot.dev,
            size_of::<DIJOYSTATE2>() as DWORD,
            (&raw mut joy).cast::<c_void>(),
        )
    };
    if gds < 0 {
        return None;
    }

    let mut raw = RawInputState {
        axes: [
            joy.lX,
            joy.lY,
            joy.lZ,
            joy.lRx,
            joy.lRy,
            joy.lRz,
            joy.rglSlider[0],
            joy.rglSlider[1],
        ],
        povs: [-1, -1],
        buttons: [false; 128],
    };
    for (dst, &src) in raw.povs.iter_mut().zip(joy.rgdwPOV.iter().take(2)) {
        *dst = if (src & 0xFFFF) == 0xFFFF || src >= 36_000 {
            -1
        } else {
            src as i32
        };
    }
    for (dst, &src) in raw.buttons.iter_mut().zip(joy.rgbButtons.iter()) {
        *dst = (src & 0x80) != 0;
    }

    slot.profile.calibration.apply(&mut raw);
    let mapped = map_input(&raw, &slot.profile);
    let gp = XInputGamepad::from(&mapped);
    if gp != slot.last_gamepad || slot.packet_number == 0 {
        slot.last_gamepad = gp;
        slot.packet_number = slot.packet_number.wrapping_add(1).max(1);
    }

    Some(XInputState {
        dw_packet_number: slot.packet_number,
        gamepad: gp,
    })
}

pub fn has_standalone_slot(self_module: HMODULE, slot_index: usize) -> bool {
    if slot_index >= MAX_SLOTS {
        return false;
    }
    let lock = STANDALONE.get_or_init(|| Mutex::new(init_standalone(self_module)));
    lock.lock()
        .is_ok_and(|g| g.as_ref().is_some_and(|ctx| slot_index < ctx.slots.len()))
}
