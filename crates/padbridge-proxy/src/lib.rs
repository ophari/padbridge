mod exports;
mod forward;
mod raw;
mod standalone;
mod state;

use std::ffi::c_void;

pub use exports::*;

use crate::raw::{
    BOOL, DLL_PROCESS_ATTACH, DLL_PROCESS_DETACH, DWORD, DisableThreadLibraryCalls, HMODULE,
};

/// # Safety
///
/// Windows DLL entry point called by the OS loader.
///
/// On `DLL_PROCESS_DETACH`, `state::detach_shm()` nulls `SHM_PTR` and unmaps the shared-memory
/// view; see `state::detach_shm` for the concurrent-unload teardown caveat.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllMain(
    hinst_dll: HMODULE,
    fdw_reason: DWORD,
    _lpv_reserved: *mut c_void,
) -> BOOL {
    match fdw_reason {
        DLL_PROCESS_ATTACH => {
            state::set_self_module(hinst_dll);
            // SAFETY: Disables `DLL_THREAD_ATTACH`/`DETACH` notifications for lower overhead.
            unsafe {
                DisableThreadLibraryCalls(hinst_dll);
            }
        }
        DLL_PROCESS_DETACH => {
            state::detach_shm();
        }
        _ => {}
    }
    1
}
