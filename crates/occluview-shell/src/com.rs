//! COM server root for the shell DLL.
//!
//! Exports `DllGetClassObject` and `DllCanUnloadNow`, starts renderer warmup for
//! a requested class, and holds the HRESULT helpers and the panic boundary
//! shared by the COM modules.

// FFI/COM glue: raw pointers, ABI casts, and generated vtable code.
#![allow(
    unsafe_code,
    clippy::missing_safety_doc,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::not_unsafe_ptr_arg_deref,
    clippy::ptr_as_ptr,
    clippy::borrow_as_ptr,
    clippy::ref_as_ptr,
    clippy::inline_always,
    clippy::unnecessary_cast,
    clippy::cast_precision_loss,
    clippy::doc_markdown,
    missing_docs
)]

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use windows::core::{HSTRING, IUnknown, Interface, GUID, HRESULT};
use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, E_FAIL, E_NOTIMPL, E_POINTER, S_FALSE, S_OK,
};

mod app_launch;
mod dib;
mod module;
mod preview;
mod stream;
mod thumbnail_provider;

use preview::PreviewHandler;

pub(crate) use module::{own_pinned_dll_module, own_unpinned_dll_module};
pub(crate) use thumbnail_provider::ThumbnailProvider;

/// CLSID string of the thumbnail provider as registered under `HKCR\CLSID`.
pub(crate) const OCCLUVIEW_THUMBNAIL_CLSID: &str = "{9F3A1B2C-4D5E-4F60-8A7B-9C0D1E2F3045}";

/// CLSID string of the preview handler as registered under `HKCR\CLSID`.
pub(crate) const OCCLUVIEW_PREVIEW_CLSID: &str = "{9F3A1B2C-4D5E-4F60-8A7B-9C0D1E2F3046}";

const OCCLUVIEW_THUMBNAIL_GUID: GUID = GUID::from_u128(0x9f3a1b2c_4d5e_4f60_8a7b_9c0d1e2f3045);
const OCCLUVIEW_PREVIEW_GUID: GUID = GUID::from_u128(0x9f3a1b2c_4d5e_4f60_8a7b_9c0d1e2f3046);

/// Largest edge in pixels that a thumbnail or preview frame may render.
pub(in crate::com) const MAX_OFFSCREEN_EDGE: u32 = 2048;

static ACTIVE_COM_OBJECTS: AtomicUsize = AtomicUsize::new(0);
static SERVER_LOCKS: AtomicUsize = AtomicUsize::new(0);

static THUMBNAIL_RENDERER_WARMUP: OnceLock<()> = OnceLock::new();
static PREVIEW_RENDERER_WARMUP: OnceLock<()> = OnceLock::new();

/// Warm the shared renderer so the first file request skips device creation.
fn spawn_renderer_warmup(class: &GUID) {
    // The warmup thread runs DLL code later; pin the module before it exists.
    if own_pinned_dll_module().is_err() {
        return;
    }

    if *class == OCCLUVIEW_THUMBNAIL_GUID {
        THUMBNAIL_RENDERER_WARMUP.get_or_init(|| {
            let _ = std::thread::Builder::new()
                .name("occluview-thumbnail-warmup".to_string())
                .spawn(occluview_thumbnail::render_thumb::prewarm_thumbnail_renderer);
        });
    } else if *class == OCCLUVIEW_PREVIEW_GUID {
        PREVIEW_RENDERER_WARMUP.get_or_init(|| {
            let _ = std::thread::Builder::new()
                .name("occluview-preview-warmup".to_string())
                .spawn(crate::offscreen_factory::prewarm_shared_shell_offscreen);
        });
    }
}

/// Lowercase file extension without the leading dot, or `None` when absent.
fn path_extension(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.trim_start_matches('.').to_ascii_lowercase())
        .filter(|ext| !ext.is_empty())
}

/// Replace the final component of path with filename; None without a backslash.
pub(crate) fn sibling_path(path: &HSTRING, filename: &str) -> Option<HSTRING> {
    let wide: &[u16] = path;
    let sep = wide.iter().rposition(|&c| c == u16::from(b'\\'))?;
    let dir = &wide[..=sep];
    let filename: Vec<u16> = filename.encode_utf16().collect();
    let mut full = dir.to_vec();
    full.extend_from_slice(&filename);
    Some(HSTRING::from_wide(&full))
}

/// Add or remove one server lock.
fn lock_server(flock: bool) {
    if flock {
        SERVER_LOCKS.fetch_add(1, Ordering::AcqRel);
    } else {
        SERVER_LOCKS.fetch_sub(1, Ordering::AcqRel);
    }
}

fn e_fail() -> windows::core::Error {
    windows::core::Error::from_hresult(E_FAIL)
}

fn e_pointer() -> windows::core::Error {
    windows::core::Error::from_hresult(E_POINTER)
}

fn e_notimpl() -> windows::core::Error {
    windows::core::Error::from_hresult(E_NOTIMPL)
}

/// `S_FALSE` as an error, so COM returns the non-fatal "not handled" status.
fn s_false() -> windows::core::Error {
    windows::core::Error::from_hresult(S_FALSE)
}

/// Run a COM entry body, turning a panic into `fallback`; a panic through the vtable aborts.
pub(crate) fn com_entry<T>(
    context: &'static str,
    fallback: impl FnOnce() -> T,
    body: impl FnOnce() -> T,
) -> T {
    catch_unwind(AssertUnwindSafe(body)).unwrap_or_else(|_panic| {
        tracing::error!(context, "panic caught at the COM boundary");
        fallback()
    })
}

/// COM class factory entry point.
///
/// Returns a class factory for the requested thumbnail or preview CLSID, and
/// `CLASS_E_CLASSNOTAVAILABLE` for any other class.
/// A null rclsid, riid or ppv returns E_POINTER; a caught panic in the body returns E_FAIL.
#[no_mangle]
pub extern "system" fn DllGetClassObject(
    rclsid: *const std::ffi::c_void,
    riid: *const std::ffi::c_void,
    ppv: *mut *mut std::ffi::c_void,
) -> HRESULT {
    com_entry(
        "DllGetClassObject",
        || E_FAIL,
        || {
            if ppv.is_null() || riid.is_null() || rclsid.is_null() {
                return E_POINTER;
            }
            // SAFETY: `rclsid` points to a GUID supplied by COM.
            let requested = unsafe { *(rclsid as *const GUID) };
            spawn_renderer_warmup(&requested);
            let factory: IUnknown = if requested == OCCLUVIEW_THUMBNAIL_GUID {
                ThumbnailProvider::new().into()
            } else if requested == OCCLUVIEW_PREVIEW_GUID {
                PreviewHandler::new().into()
            } else {
                // SAFETY: ppv is a caller-provided out-pointer.
                unsafe { *ppv = std::ptr::null_mut() };
                return CLASS_E_CLASSNOTAVAILABLE;
            };
            // SAFETY: caller-supplied COM pointers; query follows the ABI contract.
            let hr = unsafe { factory.query(riid as *const GUID, ppv) };
            if hr.is_ok() {
                S_OK
            } else {
                hr
            }
        },
    )
}

/// Reports whether the DLL may be unloaded.
///
/// `S_OK` when no COM object and no server lock is outstanding, `S_FALSE`
/// otherwise.
#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if ACTIVE_COM_OBJECTS.load(Ordering::Acquire) == 0 && SERVER_LOCKS.load(Ordering::Acquire) == 0
    {
        S_OK
    } else {
        S_FALSE
    }
}

#[cfg(test)]
mod tests;
