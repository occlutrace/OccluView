use windows::core::PCWSTR;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN,
    GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};

/// This DLL's own module handle, pinned into the process.
///
/// The preview window class stores a raw wndproc pointer into this DLL, and
/// `DllCanUnloadNow` counts only COM objects, so pin the module before
/// registering the class to keep that callback address valid.
pub(crate) fn own_pinned_dll_module() -> windows::core::Result<windows::Win32::Foundation::HMODULE>
{
    // An address inside this DLL that locates its module: `u16` so it forms a
    // `PCWSTR` (opaque here, never dereferenced) without widening the cast.
    static ANCHOR: u16 = 0;
    let mut module = windows::Win32::Foundation::HMODULE::default();
    let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN;
    let address = PCWSTR(core::ptr::addr_of!(ANCHOR));
    // SAFETY: `address` lies within this DLL; `module` is a valid out-param.
    unsafe { GetModuleHandleExW(flags, address, &mut module) }?;
    Ok(module)
}

pub(super) fn own_unpinned_dll_module() -> windows::core::Result<HMODULE> {
    // An address inside this DLL that locates its module: `u16` so it forms a
    // `PCWSTR` (opaque here, never dereferenced) without widening the cast.
    static ANCHOR: u16 = 0;
    let mut module = HMODULE::default();
    let flags =
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    let address = PCWSTR(core::ptr::addr_of!(ANCHOR));
    // SAFETY: `address` lies within this DLL; `module` is a valid out-param.
    unsafe { GetModuleHandleExW(flags, address, &mut module) }?;
    Ok(module)
}

pub(crate) fn own_module_handle() -> windows::core::Result<HMODULE> {
    let mut module = HMODULE::default();
    let flags =
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    // SAFETY: With FROM_ADDRESS, lpmodulename is interpreted as an address
    // inside the module. `DllRegisterServer` is exported from this DLL, and
    // UNCHANGED_REFCOUNT avoids changing loader lifetime during registration.
    unsafe {
        GetModuleHandleExW(
            flags,
            PCWSTR(crate::registration::DllRegisterServer as *const () as *const u16),
            &mut module,
        )
    }?;
    Ok(module)
}
