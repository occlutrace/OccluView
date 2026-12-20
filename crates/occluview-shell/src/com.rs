//! COM server root for the shell DLL: entry points, renderer warmup and shared helpers.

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
    reason = "COM and Win32 glue uses raw ABI pointers, bounded casts and concise internal docs"
)]

use std::ffi::OsString;
use std::ffi::c_void;
use std::os::windows::ffi::OsStringExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, E_FAIL, E_NOTIMPL, E_POINTER, S_FALSE, S_OK,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, REG_DWORD, REG_VALUE_TYPE, RegCloseKey,
    RegOpenKeyExW, RegQueryValueExW,
};
use windows::Win32::UI::Shell::{IShellItem, SIGDN_FILESYSPATH};
use windows::core::{Error, GUID, HRESULT, HSTRING, IUnknown, Interface, PCWSTR};

mod dib;
mod launch;
mod module;
mod preview;
mod stream;
mod thumbnail_provider;

use preview::PreviewHandler;

pub(crate) use module::{own_pinned_dll_module, own_unpinned_dll_module};
pub(crate) use thumbnail_provider::ThumbnailProvider;

/// Registry string for the thumbnail provider class ID; must match `OCCLUVIEW_THUMBNAIL_GUID`.
pub(crate) const OCCLUVIEW_THUMBNAIL_CLSID: &str = "{9F3A1B2C-4D5E-4F60-8A7B-9C0D1E2F3045}";

/// Registry string for the preview handler class ID; must match `OCCLUVIEW_PREVIEW_GUID`.
pub(crate) const OCCLUVIEW_PREVIEW_CLSID: &str = "{9F3A1B2C-4D5E-4F60-8A7B-9C0D1E2F3046}";

const OCCLUVIEW_THUMBNAIL_GUID: GUID = GUID::from_u128(0x9f3a1b2c_4d5e_4f60_8a7b_9c0d1e2f3045);

const OCCLUVIEW_PREVIEW_GUID: GUID = GUID::from_u128(0x9f3a1b2c_4d5e_4f60_8a7b_9c0d1e2f3046);

/// Largest edge in pixels that a thumbnail or preview frame may render.
pub(in crate::com) const MAX_OFFSCREEN_EDGE: u32 = 2048;

static ACTIVE_COM_OBJECTS: AtomicUsize = AtomicUsize::new(0);

static SERVER_LOCKS: AtomicUsize = AtomicUsize::new(0);

static THUMBNAIL_RENDERER_WARMUP: OnceLock<()> = OnceLock::new();

static PREVIEW_RENDERER_WARMUP: OnceLock<()> = OnceLock::new();

fn spawn_renderer_warmup(class: &GUID) {
    if *class != OCCLUVIEW_THUMBNAIL_GUID && *class != OCCLUVIEW_PREVIEW_GUID {
        return;
    }
    // The warmup thread runs DLL code later; pin the module before it exists.
    if own_pinned_dll_module().is_err() {
        return;
    }

    if *class == OCCLUVIEW_THUMBNAIL_GUID {
        THUMBNAIL_RENDERER_WARMUP.get_or_init(|| {
            // Best-effort warmup thread, failures fall back to lazy renderer setup.
            drop(
                std::thread::Builder::new()
                    .name("occluview-thumbnail-warmup".to_string())
                    .spawn(occluview_thumbnail::render_thumb::prewarm_thumbnail_renderer),
            );
        });
    } else if *class == OCCLUVIEW_PREVIEW_GUID {
        PREVIEW_RENDERER_WARMUP.get_or_init(|| {
            // Best-effort warmup thread, failures fall back to lazy renderer setup.
            drop(
                std::thread::Builder::new()
                    .name("occluview-preview-warmup".to_string())
                    .spawn(crate::offscreen_factory::prewarm_shared_shell_offscreen),
            );
        });
    }
}

fn path_extension(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.trim_start_matches('.').to_ascii_lowercase())
        .filter(|ext| !ext.is_empty())
}

fn shell_item_path(item: &IShellItem) -> windows::core::Result<PathBuf> {
    // SAFETY: `GetDisplayName` returns a CoTaskMem UTF-16 path; copy before freeing.
    let path_ptr = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH)? };
    if path_ptr.is_null() {
        return Err(e_fail());
    }
    // SAFETY: GetDisplayName returned a live NUL-terminated path; copy it.
    let path = OsString::from_wide(unsafe { path_ptr.as_wide() });
    // SAFETY: freeing the COM-owned pointer returned by GetDisplayName.
    unsafe { CoTaskMemFree(Some(path_ptr.as_ptr().cast())) };
    Ok(PathBuf::from(path))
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

/// Query one DWORD value under `HKEY_CURRENT_USER\subkey`; `None` when missing or not a DWORD.
pub(crate) fn query_hkcu_dword(subkey: PCWSTR, value_name: PCWSTR) -> Option<u32> {
    const ERROR_SUCCESS: u32 = 0;
    let mut key = HKEY::default();
    // SAFETY: `key` is a stack out-param and `subkey` is a NUL-terminated string.
    let open = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey,
            None,
            KEY_QUERY_VALUE,
            &raw mut key,
        )
    };
    if open.0 != ERROR_SUCCESS {
        return None;
    }
    let mut value_type = REG_VALUE_TYPE::default();
    let mut bytes = [0u8; 4];
    let mut byte_len = 4u32;
    // SAFETY: `bytes` is a four-byte output buffer with `byte_len` set to its size;
    // `value_name` is NUL-terminated.
    let query = unsafe {
        RegQueryValueExW(
            key,
            value_name,
            None,
            Some(&raw mut value_type),
            Some(bytes.as_mut_ptr()),
            Some(&raw mut byte_len),
        )
    };
    // Best-effort Win32 registry handle close.
    // SAFETY: `key` was opened successfully above.
    let close = unsafe { RegCloseKey(key) };
    drop(HRESULT::from_win32(close.0).ok());
    (query.0 == ERROR_SUCCESS && value_type == REG_DWORD && byte_len >= 4)
        .then(|| u32::from_le_bytes(bytes))
}

fn lock_server(flock: bool) {
    if flock {
        SERVER_LOCKS.fetch_add(1, Ordering::AcqRel);
    } else {
        SERVER_LOCKS
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                Some(count.saturating_sub(1))
            })
            .ok();
    }
}

fn e_fail() -> Error {
    Error::from_hresult(E_FAIL)
}

fn e_pointer() -> Error {
    Error::from_hresult(E_POINTER)
}

fn e_notimpl() -> Error {
    Error::from_hresult(E_NOTIMPL)
}

/// `S_FALSE` as an error, the non-fatal "not handled" status.
fn s_false() -> Error {
    Error::from_hresult(S_FALSE)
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

/// COM class factory entry point for the thumbnail or preview CLSID;
/// `CLASS_E_CLASSNOTAVAILABLE` otherwise.
#[unsafe(no_mangle)]
pub extern "system" fn DllGetClassObject(
    rclsid: *const c_void,
    riid: *const c_void,
    ppv: *mut *mut c_void,
) -> HRESULT {
    com_entry(
        "DllGetClassObject",
        || E_FAIL,
        || {
            if ppv.is_null() {
                return E_POINTER;
            }
            // SAFETY: ppv is a caller-provided out-pointer.
            unsafe { *ppv = std::ptr::null_mut() };
            if riid.is_null() || rclsid.is_null() {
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
            if hr.is_ok() { S_OK } else { hr }
        },
    )
}

/// Reports whether the DLL may be unloaded: `S_OK` when nothing is outstanding, else `S_FALSE`.
#[unsafe(no_mangle)]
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
