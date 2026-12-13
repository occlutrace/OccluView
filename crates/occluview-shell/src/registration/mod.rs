//! COM self-registration for `occluview_shell.dll`: `regsvr32` calls
//! `DllRegisterServer` to write the Explorer thumbnail and preview
//! registrations and the "Open with" ProgIDs, and `DllUnregisterServer` to
//! remove them.
//!
//! Registration mirrors the MSI layout: the thumbnail and preview CLSIDs, one
//! `ShellEx\{E357FCCD-A995-4576-B01F-234630154E96}` entry per supported
//! extension, and one per-format `MeshFile.<EXT>` ProgID with the shared 3D
//! file icon, `ThumbnailCutoff`, `TypeOverlay`, and `shell\open\command`.

// Registry FFI needs raw pointers and ABI casts, so the FFI lints are relaxed
// for this module only.
#![allow(
    unsafe_code,
    clippy::missing_safety_doc,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::not_unsafe_ptr_arg_deref,
    clippy::ptr_as_ptr,
    clippy::borrow_as_ptr,
    clippy::unnecessary_cast,
    clippy::doc_markdown,
    missing_docs
)]

mod associations;
mod clsid;
mod paths;
mod registry;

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

use crate::com::{own_module_handle, OCCLUVIEW_PREVIEW_CLSID, OCCLUVIEW_THUMBNAIL_CLSID};
use crate::{APP_EXE_NAME, SUPPORTED_EXTENSIONS, owns_extension};
use windows::Win32::Foundation::{E_FAIL, S_OK};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows::core::{HRESULT, HSTRING};

/// `regsvr32` calls this. `com_entry` contains panics because unwinding out of
/// an `extern "system"` fn aborts the process.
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

/// `regsvr32 /u occluview_shell.dll` calls this. Removes all entries.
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

/// Write every registry entry. Idempotent: re-running over existing entries
/// is a no-op (`RegCreateKeyW` opens existing keys).
///
/// ProgID registration is skipped when the app exe is not in the DLL's
/// directory; thumbnail registration still succeeds. The installer places both
/// binaries together.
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
            // ProgID and Open-with entries are safe for every extension; the
            // machine-wide extension fallback is written only for owned
            // extensions.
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

/// Remove every registry entry. Missing keys are not an error.
fn unregister_all() -> windows::core::Result<()> {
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

/// Best-effort removal: one missing key must not stop the remaining entries.
fn unregister_extension_entries(ext: &str, app_path: Option<&HSTRING>) {
    let _ = unregister_extension(ext);
    let _ = unregister_preview_extension(ext);
    let _ = unregister_system_extension(ext);
    let _ = unregister_system_preview_extension(ext);
    let _ = unregister_open_with(ext);
    let _ = unregister_extension_fallback(ext, app_path);
    let _ = unregister_progid(ext);
}

/// Tell Explorer that file associations and shell handlers changed.
pub fn notify_shell_associations_changed() {
    // SAFETY: SHChangeNotify accepts null item pointers for SHCNE_ASSOCCHANGED.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

/// Path to this DLL on disk.
fn own_dll_path() -> windows::core::Result<HSTRING> {
    let module = own_module_handle()?;
    let mut buf = [0u16; 1024];
    // SAFETY: GetModuleFileNameW writes up to `buf.len()` wide chars into our
    // stack array. `module` is resolved from an address inside this DLL.
    let n = unsafe { GetModuleFileNameW(Some(module), buf.as_mut_slice()) };
    if n == 0 {
        return Err(windows::core::Error::from_thread());
    }
    // `GetModuleFileNameW` returns `buf.len()` instead of failing when the path
    // does not fit, so treat that as an error.
    if n as usize >= buf.len() {
        return Err(windows::core::Error::from_thread());
    }
    Ok(HSTRING::from_wide(&buf[..n as usize]))
}
