#![allow(non_camel_case_types, non_snake_case, dead_code)]

use std::ffi::c_void;

use crate::dinput::dinput_types::{
    DIDATAFORMAT, DIDEVCAPS, DIDEVICEINSTANCEW, DIDEVICEOBJECTINSTANCEW, DIEFFECT, DIPROPHEADER,
};
use crate::raw::{BOOL, DWORD, GUID, HINSTANCE, HRESULT, HWND, ULONG};

pub(super) type DirectInput8CreateFn = unsafe extern "system" fn(
    hinst: HINSTANCE,
    dwVersion: DWORD,
    riidltf: *const GUID,
    ppvOut: *mut *mut c_void,
    punkOuter: *mut c_void,
) -> HRESULT;

pub(super) type EnumDevicesCallbackW =
    unsafe extern "system" fn(lpddi: *const DIDEVICEINSTANCEW, pvRef: *mut c_void) -> BOOL;

pub(super) type EnumObjectsCallbackW =
    unsafe extern "system" fn(lpddoi: *const DIDEVICEOBJECTINSTANCEW, pvRef: *mut c_void) -> BOOL;

#[repr(C)]
pub(super) struct IDirectInput8W {
    pub(super) lp_vtbl: *const IDirectInput8WVtbl,
}

#[repr(C)]
pub(super) struct IDirectInput8WVtbl {
    pub(super) QueryInterface: unsafe extern "system" fn(
        this: *mut IDirectInput8W,
        riid: *const GUID,
        ppv_obj: *mut *mut c_void,
    ) -> HRESULT,
    pub(super) AddRef: unsafe extern "system" fn(this: *mut IDirectInput8W) -> ULONG,
    pub(super) Release: unsafe extern "system" fn(this: *mut IDirectInput8W) -> ULONG,
    pub(super) CreateDevice: unsafe extern "system" fn(
        this: *mut IDirectInput8W,
        rguid: *const GUID,
        device: *mut *mut IDirectInputDevice8W,
        unk_outer: *mut c_void,
    ) -> HRESULT,
    pub(super) EnumDevices: unsafe extern "system" fn(
        this: *mut IDirectInput8W,
        dev_type: DWORD,
        callback: EnumDevicesCallbackW,
        pv_ref: *mut c_void,
        flags: DWORD,
    ) -> HRESULT,
    pub(super) GetDeviceStatus:
        unsafe extern "system" fn(this: *mut IDirectInput8W, rguid: *const GUID) -> HRESULT,
    pub(super) RunControlPanel:
        unsafe extern "system" fn(this: *mut IDirectInput8W, hwnd: HWND, flags: DWORD) -> HRESULT,
    pub(super) Initialize: unsafe extern "system" fn(
        this: *mut IDirectInput8W,
        hinst: HINSTANCE,
        version: DWORD,
    ) -> HRESULT,
    pub(super) FindDevice: unsafe extern "system" fn(
        this: *mut IDirectInput8W,
        rguid_class: *const GUID,
        name: *const u16,
        rguid_instance: *mut GUID,
    ) -> HRESULT,
    pub(super) EnumDevicesBySemantics: unsafe extern "system" fn(
        this: *mut IDirectInput8W,
        user_name: *const u16,
        action_format: *mut c_void,
        callback: *const c_void,
        pv_ref: *mut c_void,
        flags: DWORD,
    ) -> HRESULT,
    pub(super) ConfigureDevices: unsafe extern "system" fn(
        this: *mut IDirectInput8W,
        callback: *const c_void,
        params: *mut c_void,
        flags: DWORD,
        pv_ref: *mut c_void,
    ) -> HRESULT,
}

#[repr(C)]
pub(super) struct IDirectInputDevice8W {
    pub(super) lp_vtbl: *const IDirectInputDevice8WVtbl,
}

#[repr(C)]
pub(super) struct IDirectInputDevice8WVtbl {
    pub(super) QueryInterface: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        riid: *const GUID,
        ppv_obj: *mut *mut c_void,
    ) -> HRESULT,
    pub(super) AddRef: unsafe extern "system" fn(this: *mut IDirectInputDevice8W) -> ULONG,
    pub(super) Release: unsafe extern "system" fn(this: *mut IDirectInputDevice8W) -> ULONG,
    pub(super) GetCapabilities:
        unsafe extern "system" fn(this: *mut IDirectInputDevice8W, caps: *mut DIDEVCAPS) -> HRESULT,
    pub(super) EnumObjects: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        callback: EnumObjectsCallbackW,
        pv_ref: *mut c_void,
        flags: DWORD,
    ) -> HRESULT,
    pub(super) GetProperty: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        rguid_prop: *const GUID,
        pdiph: *mut DIPROPHEADER,
    ) -> HRESULT,
    pub(super) SetProperty: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        rguid_prop: *const GUID,
        pdiph: *const DIPROPHEADER,
    ) -> HRESULT,
    pub(super) Acquire: unsafe extern "system" fn(this: *mut IDirectInputDevice8W) -> HRESULT,
    pub(super) Unacquire: unsafe extern "system" fn(this: *mut IDirectInputDevice8W) -> HRESULT,
    pub(super) GetDeviceState: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        cb_data: DWORD,
        lpv_data: *mut c_void,
    ) -> HRESULT,
    pub(super) GetDeviceData: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        cb_object_data: DWORD,
        rgdod: *mut c_void,
        pdw_in_out: *mut DWORD,
        flags: DWORD,
    ) -> HRESULT,
    pub(super) SetDataFormat: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        lpdf: *const DIDATAFORMAT,
    ) -> HRESULT,
    pub(super) SetEventNotification:
        unsafe extern "system" fn(this: *mut IDirectInputDevice8W, event: *mut c_void) -> HRESULT,
    pub(super) SetCooperativeLevel: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        hwnd: HWND,
        flags: DWORD,
    ) -> HRESULT,
    pub(super) GetObjectInfo: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        pdidoi: *mut DIDEVICEOBJECTINSTANCEW,
        obj: DWORD,
        how: DWORD,
    ) -> HRESULT,
    pub(super) GetDeviceInfo: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        pdidi: *mut DIDEVICEINSTANCEW,
    ) -> HRESULT,
    pub(super) RunControlPanel: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        hwnd: HWND,
        flags: DWORD,
    ) -> HRESULT,
    pub(super) Initialize: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        hinst: HINSTANCE,
        version: DWORD,
        rguid: *const GUID,
    ) -> HRESULT,
    pub(super) CreateEffect: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        rguid: *const GUID,
        lpeff: *const DIEFFECT,
        ppdeff: *mut *mut IDirectInputEffect,
        punk_outer: *mut c_void,
    ) -> HRESULT,
    pub(super) EnumEffects: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        callback: *const c_void,
        pv_ref: *mut c_void,
        eff_type: DWORD,
    ) -> HRESULT,
    pub(super) GetEffectInfo: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        pdei: *mut c_void,
        rguid: *const GUID,
    ) -> HRESULT,
    pub(super) GetForceFeedbackState:
        unsafe extern "system" fn(this: *mut IDirectInputDevice8W, pdw_out: *mut DWORD) -> HRESULT,
    pub(super) SendForceFeedbackCommand:
        unsafe extern "system" fn(this: *mut IDirectInputDevice8W, flags: DWORD) -> HRESULT,
    pub(super) EnumCreatedEffectObjects: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        callback: *const c_void,
        pv_ref: *mut c_void,
        flags: DWORD,
    ) -> HRESULT,
    pub(super) Escape:
        unsafe extern "system" fn(this: *mut IDirectInputDevice8W, pesc: *mut c_void) -> HRESULT,
    pub(super) Poll: unsafe extern "system" fn(this: *mut IDirectInputDevice8W) -> HRESULT,
    pub(super) SendDeviceData: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        cb_object_data: DWORD,
        rgdod: *const c_void,
        pdw_in_out: *mut DWORD,
        flags: DWORD,
    ) -> HRESULT,
    pub(super) EnumEffectsInFile: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        file_name: *const u16,
        callback: *const c_void,
        pv_ref: *mut c_void,
        flags: DWORD,
    ) -> HRESULT,
    pub(super) WriteEffectToFile: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        file_name: *const u16,
        entries: DWORD,
        rg_file_eff: *mut c_void,
        flags: DWORD,
    ) -> HRESULT,
    pub(super) BuildActionMap: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        lpdiaf: *mut c_void,
        user_name: *const u16,
        flags: DWORD,
    ) -> HRESULT,
    pub(super) SetActionMap: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        lpdiaf: *mut c_void,
        user_name: *const u16,
        flags: DWORD,
    ) -> HRESULT,
    pub(super) GetImageInfo: unsafe extern "system" fn(
        this: *mut IDirectInputDevice8W,
        lpdi_dev_img_info_header: *mut c_void,
    ) -> HRESULT,
}

#[repr(C)]
pub(super) struct IDirectInputEffect {
    pub(super) lp_vtbl: *const IDirectInputEffectVtbl,
}

#[repr(C)]
pub(super) struct IDirectInputEffectVtbl {
    pub(super) QueryInterface: unsafe extern "system" fn(
        this: *mut IDirectInputEffect,
        riid: *const GUID,
        ppv_obj: *mut *mut c_void,
    ) -> HRESULT,
    pub(super) AddRef: unsafe extern "system" fn(this: *mut IDirectInputEffect) -> ULONG,
    pub(super) Release: unsafe extern "system" fn(this: *mut IDirectInputEffect) -> ULONG,
    pub(super) Initialize: unsafe extern "system" fn(
        this: *mut IDirectInputEffect,
        hinst: HINSTANCE,
        version: DWORD,
        rguid: *const GUID,
    ) -> HRESULT,
    pub(super) GetEffectGuid:
        unsafe extern "system" fn(this: *mut IDirectInputEffect, pguid: *mut GUID) -> HRESULT,
    pub(super) GetParameters: unsafe extern "system" fn(
        this: *mut IDirectInputEffect,
        peff: *mut DIEFFECT,
        flags: DWORD,
    ) -> HRESULT,
    pub(super) SetParameters: unsafe extern "system" fn(
        this: *mut IDirectInputEffect,
        peff: *const DIEFFECT,
        flags: DWORD,
    ) -> HRESULT,
    pub(super) Start: unsafe extern "system" fn(
        this: *mut IDirectInputEffect,
        iterations: DWORD,
        flags: DWORD,
    ) -> HRESULT,
    pub(super) Stop: unsafe extern "system" fn(this: *mut IDirectInputEffect) -> HRESULT,
    pub(super) GetEffectStatus:
        unsafe extern "system" fn(this: *mut IDirectInputEffect, pdw_flags: *mut DWORD) -> HRESULT,
    pub(super) Download: unsafe extern "system" fn(this: *mut IDirectInputEffect) -> HRESULT,
    pub(super) Unload: unsafe extern "system" fn(this: *mut IDirectInputEffect) -> HRESULT,
    pub(super) Escape:
        unsafe extern "system" fn(this: *mut IDirectInputEffect, pesc: *mut c_void) -> HRESULT,
}
