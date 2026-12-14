//! COM server root for the shell DLL.
//!
//! Exports `DllGetClassObject` and `DllCanUnloadNow`, implements the preview
//! handler's class factory, starts renderer warmup for a requested class, and
//! holds the HRESULT helpers and panic boundary shared by the COM modules.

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

use crate::deferred_source::DeferredSource;
use crate::stream_read::StreamRead;
use occluview_render::ThumbnailSpec;
use occluview_thumbnail::render_thumb::{
    placeholder_for_oversize_input, reserve_thumbnail_stream_job_for_request,
    try_render_thumbnail_file_with_request, try_render_thumbnail_shared_with_reservation,
    ThumbnailAttempt, ThumbnailRenderRequest, DEFAULT_THUMBNAIL_TIMEOUT,
};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use windows::core::{implement, w, IUnknown, Interface, Ref, BOOL, GUID, HRESULT, PCWSTR};
use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_NOTIMPL, E_POINTER, S_FALSE, S_OK,
};
use windows::Win32::Graphics::Gdi::HBITMAP;
use windows::Win32::System::Com::{CoTaskMemFree, IClassFactory, IClassFactory_Impl, IStream};
use windows::Win32::UI::Shell::PropertiesSystem::{
    IInitializeWithFile, IInitializeWithFile_Impl, IInitializeWithStream,
    IInitializeWithStream_Impl,
};
use windows::Win32::UI::Shell::{
    IInitializeWithItem, IInitializeWithItem_Impl, IShellItem, IThumbnailProvider,
    IThumbnailProvider_Impl, SIGDN_FILESYSPATH, WTSAT_ARGB, WTS_ALPHATYPE,
};

mod app_launch;
mod dib;
mod module;
mod stream;
mod thumbnail_provider;

pub(crate) use module::{own_module_handle, own_pinned_dll_module};
pub use thumbnail_provider::ThumbnailProvider;

mod preview;

use preview::{PreviewHandler, PreviewHandler_Impl};

/// CLSID string of the thumbnail provider as registered under `HKCR\CLSID`.
pub const OCCLUVIEW_THUMBNAIL_CLSID: &str = "{9F3A1B2C-4D5E-4F60-8A7B-9C0D1E2F3045}";

/// CLSID string of the preview handler as registered under `HKCR\CLSID`.
pub const OCCLUVIEW_PREVIEW_CLSID: &str = "{9F3A1B2C-4D5E-4F60-8A7B-9C0D1E2F3046}";

const OCCLUVIEW_THUMBNAIL_GUID: GUID = GUID::from_u128(0x9f3a1b2c_4d5e_4f60_8a7b_9c0d1e2f3045);
const OCCLUVIEW_PREVIEW_GUID: GUID = GUID::from_u128(0x9f3a1b2c_4d5e_4f60_8a7b_9c0d1e2f3046);

/// Largest edge in pixels that a thumbnail or preview frame may render.
pub(super) const MAX_OFFSCREEN_EDGE: u32 = 2048;
const PREVIEW_WINDOW_CLASS_NAME: PCWSTR = w!("OccluViewPreviewPane");
const ERROR_SUCCESS: u32 = 0;
const ERROR_FILE_NOT_FOUND: u32 = 2;
static ACTIVE_COM_OBJECTS: AtomicUsize = AtomicUsize::new(0);
static SERVER_LOCKS: AtomicUsize = AtomicUsize::new(0);
static PREVIEW_WINDOW_CLASS: OnceLock<Result<(), HRESULT>> = OnceLock::new();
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

impl IClassFactory_Impl for PreviewHandler_Impl {
    fn CreateInstance(
        &self,
        punkouter: Ref<'_, IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut std::ffi::c_void,
    ) -> windows::core::Result<()> {
        com_entry(
            "preview IClassFactory::CreateInstance",
            || Err(e_fail()),
            || {
                if ppvobject.is_null() {
                    return Err(e_pointer());
                }
                if !punkouter.is_null() {
                    return Err(windows::core::Error::from_hresult(CLASS_E_NOAGGREGATION));
                }
                let provider = PreviewHandler::new();
                let unknown: IUnknown = provider.into();
                // SAFETY: `riid` and `ppvobject` are COM-supplied; `query` follows the ABI.
                let hr = unsafe { unknown.query(riid, ppvobject) };
                if hr.is_ok() {
                    Ok(())
                } else {
                    Err(windows::core::Error::from_hresult(hr))
                }
            },
        )
    }

    fn LockServer(&self, flock: BOOL) -> windows::core::Result<()> {
        if flock.as_bool() {
            SERVER_LOCKS.fetch_add(1, Ordering::AcqRel);
        } else {
            SERVER_LOCKS.fetch_sub(1, Ordering::AcqRel);
        }
        Ok(())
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
pub(super) fn com_entry<T>(
    context: &'static str,
    fallback: impl FnOnce() -> T,
    body: impl FnOnce() -> T,
) -> T {
    catch_unwind(AssertUnwindSafe(body)).unwrap_or_else(|_panic| {
        tracing::error!(context, "panic caught at the COM boundary");
        fallback()
    })
}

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

#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if ACTIVE_COM_OBJECTS.load(Ordering::Acquire) == 0 && SERVER_LOCKS.load(Ordering::Acquire) == 0
    {
        S_OK
    } else {
        S_FALSE
    }
}
