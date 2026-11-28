use std::ffi::c_void;

use crate::dinput::dinput_consts::{
    DIDFT_ANYINSTANCE, DIDFT_AXIS, DIDFT_BUTTON, DIDFT_OPTIONAL, DIDFT_POV, DIDOI_FFACTUATOR,
    DIENUM_CONTINUE, GUID_BUTTON, GUID_POV, GUID_RXAXIS, GUID_RYAXIS, GUID_RZAXIS, GUID_SLIDER,
    GUID_XAXIS, GUID_YAXIS, GUID_ZAXIS,
};
use crate::dinput::dinput_types::{
    DIDEVICEINSTANCEW, DIDEVICEOBJECTINSTANCEW, DIJOYSTATE2, DIOBJECTDATAFORMAT,
};
use crate::raw::{BOOL, DWORD, GUID, LONG};

pub(super) unsafe extern "system" fn enum_devices_cb(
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

pub(super) unsafe extern "system" fn enum_ff_axes_cb(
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

pub(super) fn build_joystate2_objects() -> Vec<DIOBJECTDATAFORMAT> {
    let mut objs = Vec::with_capacity(140);
    push_axis_objects(&mut objs);
    push_pov_objects(&mut objs);
    push_button_objects(&mut objs);
    objs
}

fn push_axis_objects(objs: &mut Vec<DIOBJECTDATAFORMAT>) {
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
}

fn push_pov_objects(objs: &mut Vec<DIOBJECTDATAFORMAT>) {
    let pov_base = std::mem::offset_of!(DIJOYSTATE2, rgdwPOV);
    for i in 0..4 {
        objs.push(DIOBJECTDATAFORMAT {
            pguid: &GUID_POV,
            dwOfs: (pov_base + i * size_of::<DWORD>()) as DWORD,
            dwType: DIDFT_POV | DIDFT_ANYINSTANCE | DIDFT_OPTIONAL,
            dwFlags: 0,
        });
    }
}

fn push_button_objects(objs: &mut Vec<DIOBJECTDATAFORMAT>) {
    let btn_base = std::mem::offset_of!(DIJOYSTATE2, rgbButtons);
    for i in 0..128 {
        objs.push(DIOBJECTDATAFORMAT {
            pguid: &GUID_BUTTON,
            dwOfs: (btn_base + i) as DWORD,
            dwType: DIDFT_BUTTON | DIDFT_ANYINSTANCE | DIDFT_OPTIONAL,
            dwFlags: 0,
        });
    }
}
