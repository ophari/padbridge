use std::ffi::c_void;
use std::marker::PhantomData;

use crate::dinput::dinput_com::IDirectInputDevice8W;
use crate::dinput::dinput_consts::{
    DIDC_FORCEFEEDBACK, DIDF_ABSAXIS, DIERR_INPUTLOST, DIERR_NOTACQUIRED, DIPH_DEVICE,
    DIPROP_DEADZONE, DIPROP_RANGE,
};
use crate::dinput::dinput_data_format::build_joystate2_objects;
use crate::dinput::dinput_types::{
    DIDATAFORMAT, DIDEVCAPS, DIJOYSTATE2, DIOBJECTDATAFORMAT, DIPROPDWORD, DIPROPHEADER,
    DIPROPRANGE, DeviceCapabilities, DirectInputError, RawJoyState2,
};
use crate::dinput::dinput8::DINPUT_COM_LOCK;
use crate::raw::DWORD;
use crate::window::WindowHandle;

/// Safe wrapper over `IDirectInputDevice8W`. Confined to the creating thread (`!Send`, `!Sync`).
pub struct DirectInputDevice {
    ptr: *mut IDirectInputDevice8W,
    _not_send: PhantomData<*mut ()>,
}

impl DirectInputDevice {
    pub(super) fn from_raw(ptr: *mut IDirectInputDevice8W) -> Self {
        Self {
            ptr,
            _not_send: PhantomData,
        }
    }

    pub(super) const fn raw_ptr(&self) -> *mut IDirectInputDevice8W {
        self.ptr
    }

    pub(super) fn set_joystate2_data_format(&self) -> Result<(), DirectInputError> {
        let mut objects = build_joystate2_objects();
        let format = DIDATAFORMAT {
            dwSize: size_of::<DIDATAFORMAT>() as DWORD,
            dwObjSize: size_of::<DIOBJECTDATAFORMAT>() as DWORD,
            dwFlags: DIDF_ABSAXIS,
            dwDataSize: size_of::<DIJOYSTATE2>() as DWORD,
            dwNumObjs: objects.len() as DWORD,
            rgodf: objects.as_mut_ptr(),
        };

        // SAFETY: Per the Windows DirectInput8 contract, `IDirectInputDevice8W::SetDataFormat`
        // reads and copies `DIDATAFORMAT` and its `rgodf` array synchronously before returning
        // (it does NOT retain pointers into caller memory). `format` and `objects` stay valid
        // and unmoved for the entire duration of the call, so dropping `objects` afterward is sound.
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
            diph: device_prop_header(size_of::<DIPROPRANGE>()),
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
            diph: device_prop_header(size_of::<DIPROPRANGE>()),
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
            diph: device_prop_header(size_of::<DIPROPDWORD>()),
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
        self.poll_with_reacquire()?;
        let raw = self.get_state_with_reacquire()?;
        Ok(convert_joystate2(&raw))
    }

    fn poll_with_reacquire(&self) -> Result<(), DirectInputError> {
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
        Ok(())
    }

    fn get_state_with_reacquire(&self) -> Result<DIJOYSTATE2, DirectInputError> {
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
        Ok(raw)
    }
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

pub(super) fn device_prop_header(struct_size: usize) -> DIPROPHEADER {
    DIPROPHEADER {
        dwSize: struct_size as DWORD,
        dwHeaderSize: size_of::<DIPROPHEADER>() as DWORD,
        dwObj: 0,
        dwHow: DIPH_DEVICE,
    }
}

fn convert_joystate2(raw: &DIJOYSTATE2) -> RawJoyState2 {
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
    out
}
