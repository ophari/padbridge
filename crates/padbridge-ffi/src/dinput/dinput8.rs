use std::ffi::c_void;
use std::marker::PhantomData;
use std::sync::{Mutex, OnceLock};

use crate::dinput::dinput_com::{DirectInput8CreateFn, IDirectInput8W, IDirectInputDevice8W};
use crate::dinput::dinput_consts::{
    DI8DEVCLASS_GAMECTRL, DIEDFL_ATTACHEDONLY, DIRECTINPUT_VERSION, IID_IDIRECTINPUT8W,
};
use crate::dinput::dinput_data_format::enum_devices_cb;
use crate::dinput::dinput_device::DirectInputDevice;
use crate::dinput::dinput_types::{
    DIDEVICEINSTANCEW, DeviceGuid, DirectInputError, EnumeratedDevice,
};
use crate::raw::{
    FreeLibrary, GetModuleHandleW, GetProcAddress, LoadLibraryW, from_wide_null, to_wide_null,
};

struct DInputLibrary {
    create_fn: DirectInput8CreateFn,
}

static DINPUT_LIB: OnceLock<Result<DInputLibrary, DirectInputError>> = OnceLock::new();

impl DInputLibrary {
    fn get() -> Result<&'static Self, DirectInputError> {
        DINPUT_LIB
            .get_or_init(Self::load)
            .as_ref()
            .map_err(Clone::clone)
    }

    fn load() -> Result<Self, DirectInputError> {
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
        let proc = unsafe { GetProcAddress(module, c"DirectInput8Create".as_ptr().cast::<u8>()) };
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
    }
}

pub fn is_dinput8_available() -> bool {
    DInputLibrary::get().is_ok()
}

/// Process-wide serialization lock for `dinput8.dll` COM object creation and HID device enumeration
/// (`DirectInput8Create`, `EnumDevices`, `CreateDevice`, `Release`) so concurrent UI + mapper threads
/// never race inside `dinput8.dll`'s internal HID enumeration lock.
pub(super) static DINPUT_COM_LOCK: Mutex<()> = Mutex::new(());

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

    fn collect_raw_instances(&self) -> Result<Vec<DIDEVICEINSTANCEW>, DirectInputError> {
        let mut raw_instances: Vec<DIDEVICEINSTANCEW> = Vec::new();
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
        Ok(raw_instances)
    }

    fn query_caps_tuple(&self, instance_guid: DeviceGuid) -> (u8, u8, u8, bool) {
        let Ok(dev) = self.open_device(instance_guid) else {
            return (0, 0, 0, false);
        };
        let Ok(caps) = dev.capabilities() else {
            return (0, 0, 0, false);
        };
        (
            caps.buttons.min(u8::MAX as u32) as u8,
            caps.axes.min(u8::MAX as u32) as u8,
            caps.povs.min(u8::MAX as u32) as u8,
            caps.supports_ff,
        )
    }

    fn enum_game_controllers_inner(
        &self,
        query_caps: bool,
    ) -> Result<Vec<EnumeratedDevice>, DirectInputError> {
        let raw_instances = self.collect_raw_instances()?;
        let mut devices = Vec::with_capacity(raw_instances.len());
        for inst in raw_instances {
            let instance_guid = DeviceGuid(inst.guidInstance);
            let product_guid = DeviceGuid(inst.guidProduct);
            let (vid, pid) = product_guid.vid_pid();
            let (button_count, axis_count, pov_count, supports_ff) = if query_caps {
                self.query_caps_tuple(instance_guid)
            } else {
                (0, 0, 0, false)
            };
            devices.push(EnumeratedDevice {
                instance_guid,
                product_guid,
                instance_name: from_wide_null(&inst.tszInstanceName),
                product_name: from_wide_null(&inst.tszProductName),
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

        let device = DirectInputDevice::from_raw(dev_ptr);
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
