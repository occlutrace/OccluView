use windows::core::PCWSTR;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN,
    GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};

pub(crate) fn own_pinned_dll_module() -> windows::core::Result<windows::Win32::Foundation::HMODULE>
{
    // Anchor address inside this DLL; `u16` forms an opaque `PCWSTR` without widening.
    static ANCHOR: u16 = 0;
    let mut module = windows::Win32::Foundation::HMODULE::default();
    let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN;
    let address = PCWSTR(core::ptr::addr_of!(ANCHOR));
    // SAFETY: `address` lies within this DLL; `module` is a valid out-param.
    unsafe { GetModuleHandleExW(flags, address, &mut module) }?;
    Ok(module)
}

pub(super) fn own_unpinned_dll_module() -> windows::core::Result<HMODULE> {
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
    // SAFETY: With FROM_ADDRESS, lpmodulename is an address inside this DLL;
    // DllRegisterServer is exported here and UNCHANGED_REFCOUNT keeps loader lifetime.
    unsafe {
        GetModuleHandleExW(
            flags,
            PCWSTR(crate::registration::DllRegisterServer as *const () as *const u16),
            &mut module,
        )
    }?;
    Ok(module)
}
