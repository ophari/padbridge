use std::ffi::c_void;
use std::marker::PhantomData;

use crate::dinput::dinput_com::IDirectInputEffect;
use crate::dinput::dinput_consts::{
    DI_FFNOMINALMAX, DIDFT_AXIS, DIEB_NOTRIGGER, DIEFF_CARTESIAN, DIEFF_OBJECTOFFSETS, DIEP_GAIN,
    DIEP_START, DIERR_NOTACQUIRED, DIPROP_AUTOCENTER, GUID_CONSTANT_FORCE, GUID_SINE,
};
use crate::dinput::dinput_data_format::enum_ff_axes_cb;
use crate::dinput::dinput_device::{DirectInputDevice, device_prop_header};
use crate::dinput::dinput_types::{
    DICONSTANTFORCE, DIEFFECT, DIPERIODIC, DIPROPDWORD, DirectInputError,
};
use crate::raw::{DWORD, GUID, HRESULT, LONG};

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

impl DirectInputDevice {
    pub fn create_rumble_effect(&self) -> Result<DirectInputEffect, DirectInputError> {
        let mut axis_ofs = self.first_ff_actuator_offset();
        let mut dir: LONG = 0;
        self.disable_autocenter_best_effort();

        let mut const_force = DICONSTANTFORCE {
            lMagnitude: DI_FFNOMINALMAX as LONG,
        };
        let mut eff = build_rumble_effect_desc(
            &raw mut axis_ofs,
            &raw mut dir,
            size_of::<DICONSTANTFORCE>() as DWORD,
            (&raw mut const_force).cast::<c_void>(),
        );

        let eff_ptr = self
            .try_create_effect(&GUID_CONSTANT_FORCE, &eff)
            .or_else(|_| {
                let mut periodic = DIPERIODIC {
                    dwMagnitude: DI_FFNOMINALMAX,
                    lOffset: 0,
                    dwPhase: 0,
                    dwPeriod: 50_000,
                };
                eff.cbTypeSpecificParams = size_of::<DIPERIODIC>() as DWORD;
                eff.lpvTypeSpecificParams = (&raw mut periodic).cast::<c_void>();
                self.try_create_effect(&GUID_SINE, &eff)
            })
            .map_err(|hr| DirectInputError::new("IDirectInputDevice8W::CreateEffect", hr))?;

        Ok(DirectInputEffect {
            ptr: eff_ptr,
            _not_send: PhantomData,
        })
    }

    fn first_ff_actuator_offset(&self) -> DWORD {
        let mut ff_axes: Vec<DWORD> = Vec::new();
        let dev = self.raw_ptr();
        // SAFETY: `ff_axes` lives on the stack across `EnumObjects` and collects actuator axis offsets.
        let _ = unsafe {
            ((*(*dev).lp_vtbl).EnumObjects)(
                dev,
                enum_ff_axes_cb,
                (&raw mut ff_axes).cast::<c_void>(),
                DIDFT_AXIS,
            )
        };
        ff_axes.first().copied().unwrap_or(0)
    }

    fn disable_autocenter_best_effort(&self) {
        let auto_prop = DIPROPDWORD {
            diph: device_prop_header(size_of::<DIPROPDWORD>()),
            dwData: 0,
        };
        let dev = self.raw_ptr();
        // SAFETY: `DIPROPDWORD` starts with `DIPROPHEADER` and has exact `dwSize`/`dwHeaderSize`.
        let _ = unsafe { ((*(*dev).lp_vtbl).SetProperty)(dev, DIPROP_AUTOCENTER, &auto_prop.diph) };
    }

    fn try_create_effect(
        &self,
        guid: &GUID,
        eff: &DIEFFECT,
    ) -> Result<*mut IDirectInputEffect, HRESULT> {
        let mut eff_ptr: *mut IDirectInputEffect = std::ptr::null_mut();
        let dev = self.raw_ptr();
        // SAFETY: `eff` and its pointed-to buffers stay valid for the synchronous `CreateEffect` call.
        let hr = unsafe {
            ((*(*dev).lp_vtbl).CreateEffect)(dev, guid, eff, &mut eff_ptr, std::ptr::null_mut())
        };
        if hr < 0 || eff_ptr.is_null() {
            Err(hr)
        } else {
            Ok(eff_ptr)
        }
    }
}

fn build_rumble_effect_desc(
    axes_ptr: *mut DWORD,
    dir_ptr: *mut LONG,
    cb_params: DWORD,
    params_ptr: *mut c_void,
) -> DIEFFECT {
    DIEFFECT {
        dwSize: size_of::<DIEFFECT>() as DWORD,
        dwFlags: DIEFF_CARTESIAN | DIEFF_OBJECTOFFSETS,
        dwDuration: 0xFFFF_FFFF,
        dwSamplePeriod: 0,
        dwGain: 0,
        dwTriggerButton: DIEB_NOTRIGGER,
        dwTriggerRepeatInterval: 0,
        cAxes: 1,
        rgdwAxes: axes_ptr,
        rglDirection: dir_ptr,
        lpEnvelope: std::ptr::null_mut(),
        cbTypeSpecificParams: cb_params,
        lpvTypeSpecificParams: params_ptr,
        dwStartDelay: 0,
    }
}

impl DirectInputEffect {
    pub fn set_intensity(&self, left: u16, right: u16) -> Result<(), DirectInputError> {
        let gain = scale_rumble_to_gain(left, right);
        if gain == 0 {
            return self.stop_effect();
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

    fn stop_effect(&self) -> Result<(), DirectInputError> {
        // SAFETY: `self.ptr` is a valid `IDirectInputEffect`.
        let hr = unsafe { ((*(*self.ptr).lp_vtbl).Stop)(self.ptr) };
        if hr < 0 && hr != DIERR_NOTACQUIRED {
            return Err(DirectInputError::new("IDirectInputEffect::Stop", hr));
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
