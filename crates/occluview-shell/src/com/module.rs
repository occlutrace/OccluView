use windows::core::PCWSTR;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN,
    GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};

/// This DLL's handle, pinned for the life of the process.
pub(crate) fn own_pinned_dll_module() -> windows::core::Result<HMODULE> {
    // Anchor address inside this DLL; `u16` forms an opaque `PCWSTR` without widening.
    static ANCHOR: u16 = 0;
    let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN;
    module_from_address(PCWSTR(core::ptr::addr_of!(ANCHOR)), flags)
}

/// This DLL's handle without incrementing its reference count.
pub(super) fn own_unpinned_dll_module() -> windows::core::Result<HMODULE> {
    static ANCHOR: u16 = 0;
    let flags =
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    module_from_address(PCWSTR(core::ptr::addr_of!(ANCHOR)), flags)
}

/// This DLL's handle, located from the `DllRegisterServer` export address.
pub(crate) fn own_module_handle() -> windows::core::Result<HMODULE> {
    let flags =
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    // SAFETY: With FROM_ADDRESS the pointer must lie in this DLL; `DllRegisterServer` is exported here.
    module_from_address(
        PCWSTR(crate::registration::DllRegisterServer as *const () as *const u16),
        flags,
    )
}

/// Handle of the DLL that contains `address`, resolved with `flags`.
fn module_from_address(address: PCWSTR, flags: u32) -> windows::core::Result<HMODULE> {
    let mut module = HMODULE::default();
    // SAFETY: `address` lies within this DLL; `module` is a valid out-param.
    unsafe { GetModuleHandleExW(flags, address, &mut module) }?;
    Ok(module)
}
