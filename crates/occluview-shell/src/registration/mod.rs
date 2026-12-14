//! Self-registration for the shell DLL and the shell-association notification.
//!
//! `DllRegisterServer` writes both handler CLSIDs, the approved-extension and
//! preview-handler lists, the per-extension and `SystemFileAssociations` handler
//! keys and, when the app exe sits beside the DLL, the `MeshFile.{EXT}` ProgIDs,
//! `.ext` fallback values, Open with entries and file icons.
//!
//! `DllUnregisterServer` deletes the CLSID and ProgID trees unconditionally and
//! removes the handler, `.ext` default, Open with and icon values that name
//! OccluView. A missing key counts as success.

// FFI needs raw pointers and ABI casts; the matching lints are relaxed here.
#![allow(
    unsafe_code,
    clippy::missing_safety_doc,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::not_unsafe_ptr_arg_deref,
    clippy::ptr_as_ptr,
    clippy::borrow_as_ptr,
    clippy::unnecessary_cast,
    clippy::doc_markdown
)]

mod associations;
mod clsid;
mod paths;
mod registry;

use windows::Win32::Foundation::{E_FAIL, S_OK};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows::core::{HRESULT, HSTRING};

use associations::{
    LEGACY_OCCLUVIEW_PROGID, register_extension, register_extension_fallback, register_open_with,
    register_preview_extension, register_progid, register_system_extension,
    register_system_preview_extension, unregister_extension, unregister_extension_fallback,
    unregister_open_with, unregister_preview_extension, unregister_progid,
    unregister_system_extension, unregister_system_preview_extension,
};
use clsid::{
    register_approved_shell_extension, register_clsid, register_preview_handler_clsid,
    register_preview_handlers_list, unregister_approved_shell_extension, unregister_clsid,
    unregister_preview_handler_clsid, unregister_preview_handlers_list,
};
use paths::app_exe_path;
use registry::delete_tree;

use crate::com::{OCCLUVIEW_PREVIEW_CLSID, OCCLUVIEW_THUMBNAIL_CLSID, own_unpinned_dll_module};
use crate::{APP_EXE_NAME, SUPPORTED_EXTENSIONS, owns_extension};

/// Register the shell DLL.
///
/// Writes the CLSIDs, handler lists, per-extension keys, ProgIDs, Open with
/// entries and icons. Returns `E_FAIL` if any write fails.
#[no_mangle]
pub extern "system" fn DllRegisterServer() -> HRESULT {
    crate::com::com_entry(
        "DllRegisterServer",
        || E_FAIL,
        || match register_all() {
            Ok(()) => S_OK,
            Err(e) => {
                tracing::error!(error = ?e, "DllRegisterServer failed");
                E_FAIL
            }
        },
    )
}

/// Unregister the shell DLL.
///
/// Deletes both handler CLSIDs and then removes the `MeshFile.{EXT}` ProgID
/// trees, handler lists, per-extension keys, Open with entries and icon values,
/// each best effort. Returns `E_FAIL` when a CLSID removal fails.
#[no_mangle]
pub extern "system" fn DllUnregisterServer() -> HRESULT {
    crate::com::com_entry(
        "DllUnregisterServer",
        || E_FAIL,
        || match unregister_all() {
            Ok(()) => S_OK,
            Err(e) => {
                tracing::error!(error = ?e, "DllUnregisterServer failed");
                E_FAIL
            }
        },
    )
}

/// Write every registry entry in order; idempotent, and a failure leaves the
/// entries already written in place. Without the app exe beside the DLL, ProgID,
/// `.ext` fallback and Open with registration are skipped after a warning.
fn register_all() -> windows::core::Result<()> {
    let dll_path = own_dll_path()?;
    register_clsid(&dll_path)?;
    register_preview_handler_clsid(&dll_path)?;
    register_approved_shell_extension()?;
    register_preview_handlers_list()?;
    let our_clsid = HSTRING::from(OCCLUVIEW_THUMBNAIL_CLSID);
    let preview_clsid = HSTRING::from(OCCLUVIEW_PREVIEW_CLSID);
    for &ext in SUPPORTED_EXTENSIONS {
        if !owns_extension(ext) {
            continue;
        }
        register_extension(ext, &our_clsid)?;
        register_preview_extension(ext, &preview_clsid)?;
        register_system_extension(ext, &our_clsid)?;
        register_system_preview_extension(ext, &preview_clsid)?;
    }
    if let Some(app_path) = app_exe_path(&dll_path) {
        for &ext in SUPPORTED_EXTENSIONS {
            register_progid(ext, &app_path)?;
            if owns_extension(ext) {
                register_extension_fallback(ext, &app_path)?;
            }
            register_open_with(ext)?;
        }
    } else {
        tracing::warn!(
            "app exe '{}' not found next to DLL; skipping Open-with ProgID registration",
            APP_EXE_NAME
        );
    }
    notify_shell_associations_changed();
    Ok(())
}

fn unregister_all() -> windows::core::Result<()> {
    // Unregister still removes entries when the DLL path cannot be resolved.
    let dll_path = own_dll_path().unwrap_or_default();
    let app_path = app_exe_path(&dll_path);
    unregister_clsid()?;
    unregister_preview_handler_clsid()?;
    let _ = unregister_approved_shell_extension();
    let _ = unregister_preview_handlers_list();
    for &ext in SUPPORTED_EXTENSIONS {
        unregister_extension_entries(ext, app_path.as_ref());
    }
    let _ = delete_tree(&HSTRING::from(LEGACY_OCCLUVIEW_PROGID));
    notify_shell_associations_changed();
    Ok(())
}

fn unregister_extension_entries(ext: &str, app_path: Option<&HSTRING>) {
    let _ = unregister_extension(ext);
    let _ = unregister_preview_extension(ext);
    let _ = unregister_system_extension(ext);
    let _ = unregister_system_preview_extension(ext);
    let _ = unregister_open_with(ext);
    let _ = unregister_extension_fallback(ext, app_path);
    let _ = unregister_progid(ext);
}

/// Notify Explorer that file associations changed.
pub fn notify_shell_associations_changed() {
    // SAFETY: SHChangeNotify accepts null item pointers for SHCNE_ASSOCCHANGED.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

fn own_dll_path() -> windows::core::Result<HSTRING> {
    let module = own_unpinned_dll_module()?;
    let mut buf = [0u16; 1024];
    // SAFETY: writes at most `buf.len()` wide chars; `module` is this DLL.
    let n = unsafe { GetModuleFileNameW(Some(module), buf.as_mut_slice()) };
    if n == 0 {
        return Err(windows::core::Error::from_thread());
    }
    // `GetModuleFileNameW` returns `buf.len()` when the path does not fit.
    if n as usize >= buf.len() {
        return Err(windows::core::Error::from_thread());
    }
    Ok(HSTRING::from_wide(&buf[..n as usize]))
}
