//! `IThumbnailProvider` for one Explorer thumbnail request.

use std::os::windows::ffi::OsStringExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
#[cfg(feature = "diagnostic-logs")]
use std::time::Instant;
use windows::Win32::Foundation::CLASS_E_NOAGGREGATION;
use windows::Win32::Graphics::Gdi::HBITMAP;
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl, IStream};
use windows::Win32::UI::Shell::PropertiesSystem::{
    IInitializeWithFile, IInitializeWithFile_Impl, IInitializeWithStream,
    IInitializeWithStream_Impl,
};
use windows::Win32::UI::Shell::{
    IInitializeWithItem, IInitializeWithItem_Impl, IShellItem, IThumbnailProvider,
    IThumbnailProvider_Impl, WTS_ALPHATYPE, WTSAT_ARGB,
};
use windows::core::{BOOL, GUID, IUnknown, Interface, PCWSTR, Ref, implement};

use occluview_render::ThumbnailSpec;
use occluview_thumbnail::render_thumb::{
    DEFAULT_THUMBNAIL_TIMEOUT, ThumbnailAttempt, ThumbnailRenderRequest,
    placeholder_for_oversize_input, reserve_thumbnail_stream_job_for_request,
    try_render_thumbnail_file_with_request, try_render_thumbnail_shared_with_reservation,
};
use occluview_thumbnail::stream_read::StreamRead;

use super::dib::pixels_to_hbitmap;
use super::{
    ACTIVE_COM_OBJECTS, MAX_OFFSCREEN_EDGE, com_entry, e_fail, e_pointer, path_extension, stream,
};
use crate::deferred_source::{DeferredSource, SourceToken};
#[cfg(feature = "diagnostic-logs")]
use crate::shell_diagnostics::{
    Adapter, Component, ErrorClass, Outcome, Stage, elapsed_ms_since, prepare_writer, record_event,
    record_shell_failure,
};

/// COM thumbnail provider for one shell request; not agile.
#[implement(
    IThumbnailProvider,
    IInitializeWithFile,
    IInitializeWithItem,
    IInitializeWithStream,
    IClassFactory,
    Agile = false
)]
pub struct ThumbnailProvider {
    bytes: std::cell::RefCell<Arc<[u8]>>,
    source: std::cell::RefCell<DeferredSource<IStream>>,
    oversize_stream_len: std::cell::Cell<Option<usize>>,
}

struct ThumbnailStreamBytesGuard<'a> {
    bytes: &'a std::cell::RefCell<Arc<[u8]>>,
    source: &'a std::cell::RefCell<DeferredSource<IStream>>,
    activation: SourceToken,
}

impl<'a> ThumbnailStreamBytesGuard<'a> {
    fn new(
        bytes: &'a std::cell::RefCell<Arc<[u8]>>,
        source: &'a std::cell::RefCell<DeferredSource<IStream>>,
        activation: SourceToken,
    ) -> Self {
        Self {
            bytes,
            source,
            activation,
        }
    }
}

impl Drop for ThumbnailStreamBytesGuard<'_> {
    fn drop(&mut self) {
        let still_current = self
            .source
            .try_borrow()
            .is_ok_and(|source| source.is_current(self.activation));
        if !still_current {
            return;
        }
        if let Ok(mut bytes) = self.bytes.try_borrow_mut() {
            *bytes = Arc::<[u8]>::from([]);
        } else {
            tracing::warn!("thumbnail stream buffer remained borrowed while releasing request");
        }
    }
}

impl ThumbnailProvider {
    /// Create a provider with no staged source; counts toward `DllCanUnloadNow` until dropped.
    pub fn new() -> Self {
        ACTIVE_COM_OBJECTS.fetch_add(1, Ordering::AcqRel);
        Self {
            bytes: std::cell::RefCell::new(Arc::<[u8]>::from([])),
            source: std::cell::RefCell::new(DeferredSource::default()),
            oversize_stream_len: std::cell::Cell::new(None),
        }
    }

    fn render_to_hbitmap(
        &self,
        size: u32,
        #[cfg(feature = "diagnostic-logs")] started: Instant,
    ) -> windows::core::Result<HBITMAP> {
        let size_px = size.clamp(1, MAX_OFFSCREEN_EDGE) as u16;
        let spec = ThumbnailSpec {
            size_px,
            ..Default::default()
        };
        match self.thumbnail_attempt(spec) {
            ThumbnailAttempt::Bitmap(pixels) => {
                let bitmap = pixels_to_hbitmap(&pixels, u32::from(size_px), u32::from(size_px));
                #[cfg(feature = "diagnostic-logs")]
                if bitmap.is_ok() {
                    record_event(
                        Component::Thumbnail,
                        Stage::BitmapPublish,
                        Outcome::Completed,
                        Adapter::NotObserved,
                        elapsed_ms_since(started),
                    );
                } else {
                    record_shell_failure(
                        Component::Thumbnail,
                        Stage::BitmapPublish,
                        Adapter::NotObserved,
                        ErrorClass::Windows,
                        elapsed_ms_since(started),
                    );
                }
                bitmap
            }
            ThumbnailAttempt::TransientFailure => {
                #[cfg(feature = "diagnostic-logs")]
                record_shell_failure(
                    Component::Thumbnail,
                    Stage::Render,
                    Adapter::NotObserved,
                    ErrorClass::Transient,
                    elapsed_ms_since(started),
                );
                Err(e_fail())
            }
        }
    }

    fn thumbnail_attempt(&self, spec: ThumbnailSpec) -> ThumbnailAttempt {
        let produced = catch_unwind(AssertUnwindSafe(|| self.render_attempt(spec)));
        let attempt = produced.unwrap_or_else(|_panic| {
            tracing::error!(
                "thumbnail render panicked; reporting transient failure to keep the COM boundary safe"
            );
            ThumbnailAttempt::TransientFailure
        });

        let expected = usize::from(spec.size_px) * usize::from(spec.size_px) * 4;
        match attempt {
            ThumbnailAttempt::Bitmap(pixels) if pixels.len() == expected => {
                ThumbnailAttempt::Bitmap(pixels)
            }
            ThumbnailAttempt::Bitmap(pixels) => {
                tracing::warn!(
                    got = pixels.len(),
                    expected,
                    "thumbnail pixels had an unexpected size; reporting transient failure"
                );
                ThumbnailAttempt::TransientFailure
            }
            ThumbnailAttempt::TransientFailure => ThumbnailAttempt::TransientFailure,
        }
    }

    fn render_attempt(&self, spec: ThumbnailSpec) -> ThumbnailAttempt {
        let request = ThumbnailRenderRequest::new(DEFAULT_THUMBNAIL_TIMEOUT);
        if let Some(byte_len) = self.oversize_stream_len.get() {
            return ThumbnailAttempt::Bitmap(placeholder_for_oversize_input(spec, byte_len));
        }
        let source_path = self.source.borrow().path().map(PathBuf::from);
        if let Some(path) = source_path {
            return try_render_thumbnail_file_with_request(&path, spec, request);
        }
        let activation = self.source.borrow().token();
        let _stream_bytes_guard =
            ThumbnailStreamBytesGuard::new(&self.bytes, &self.source, activation);
        let Some(reservation) = reserve_thumbnail_stream_job_for_request(request) else {
            tracing::warn!(
                "thumbnail stream budget was busy; reporting transient failure instead of overcommitting dllhost"
            );
            return ThumbnailAttempt::TransientFailure;
        };
        let ext = self.source.borrow().extension().map(str::to_owned);
        let bytes = match self.ensure_stream_bytes(request, activation) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => {
                tracing::warn!(
                    "shell stream unavailable for this request; reporting transient failure"
                );
                return ThumbnailAttempt::TransientFailure;
            }
            Err(error) => {
                tracing::warn!(
                    ?error,
                    "shell stream read failed; reporting transient failure"
                );
                return ThumbnailAttempt::TransientFailure;
            }
        };

        if !self.source.borrow().is_current(activation) {
            return ThumbnailAttempt::TransientFailure;
        }
        let attempt = if let Some(byte_len) = self.oversize_stream_len.get() {
            ThumbnailAttempt::Bitmap(placeholder_for_oversize_input(spec, byte_len))
        } else {
            try_render_thumbnail_shared_with_reservation(ext, bytes, spec, reservation)
        };

        if !self.source.borrow().is_current(activation) {
            return ThumbnailAttempt::TransientFailure;
        }
        attempt
    }

    fn ensure_stream_bytes(
        &self,
        request: ThumbnailRenderRequest,
        activation: SourceToken,
    ) -> windows::core::Result<Option<Arc<[u8]>>> {
        if !self.source.borrow().is_current(activation) {
            return Ok(None);
        }
        let cached = self.bytes.borrow().clone();
        if !cached.is_empty() {
            return Ok(Some(cached));
        }

        let pending = self.source.borrow_mut().take_pending_stream();
        let Some((stream, _extension, taken_activation)) = pending else {
            return Ok(None);
        };
        if taken_activation != activation {
            return Ok(None);
        }

        let stream_result = stream::rewind_and_read_until(&stream, request.response_deadline());

        if !self.source.borrow().is_current(activation) {
            return Ok(None);
        }

        match stream_result? {
            StreamRead::Complete(bytes) => {
                let bytes = Arc::<[u8]>::from(bytes);
                *self.bytes.borrow_mut() = bytes.clone();
                self.oversize_stream_len.set(None);
                Ok(Some(bytes))
            }
            StreamRead::OverCap { byte_len } => {
                *self.bytes.borrow_mut() = Arc::<[u8]>::from([]);
                self.oversize_stream_len.set(Some(byte_len));
                Ok(Some(Arc::<[u8]>::from([])))
            }
            StreamRead::ReadFailed | StreamRead::TimedOut => {
                *self.bytes.borrow_mut() = Arc::<[u8]>::from([]);
                Ok(None)
            }
        }
    }

    fn initialize_path(&self, path: PathBuf) {
        *self.bytes.borrow_mut() = Arc::<[u8]>::from([]);
        let retired = self
            .source
            .borrow_mut()
            .initialize_path(path.clone(), path_extension(&path));
        self.oversize_stream_len.set(None);
        drop(retired);
    }
}

impl Drop for ThumbnailProvider {
    fn drop(&mut self) {
        ACTIVE_COM_OBJECTS.fetch_sub(1, Ordering::AcqRel);
    }
}

impl Default for ThumbnailProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl IThumbnailProvider_Impl for ThumbnailProvider_Impl {
    fn GetThumbnail(
        &self,
        cx: u32,
        phbmp: *mut HBITMAP,
        pdwalpha: *mut WTS_ALPHATYPE,
    ) -> windows::core::Result<()> {
        com_entry(
            "IThumbnailProvider::GetThumbnail",
            || Err(e_fail()),
            || {
                #[cfg(feature = "diagnostic-logs")]
                let started = Instant::now();
                #[cfg(feature = "diagnostic-logs")]
                prepare_writer();
                #[cfg(feature = "diagnostic-logs")]
                record_event(
                    Component::Thumbnail,
                    Stage::Activation,
                    Outcome::Started,
                    Adapter::NotObserved,
                    0,
                );
                if phbmp.is_null() || pdwalpha.is_null() {
                    #[cfg(feature = "diagnostic-logs")]
                    record_shell_failure(
                        Component::Thumbnail,
                        Stage::ComReturn,
                        Adapter::NotObserved,
                        ErrorClass::Windows,
                        elapsed_ms_since(started),
                    );
                    return Err(e_pointer());
                }
                // SAFETY: `phbmp` was checked non-null and is a caller-owned out-slot.
                unsafe { *phbmp = HBITMAP::default() };
                // SAFETY: `pdwalpha` was checked non-null and is a caller-owned out-slot.
                unsafe { *pdwalpha = WTS_ALPHATYPE::default() };
                let result = self.this.render_to_hbitmap(
                    cx,
                    #[cfg(feature = "diagnostic-logs")]
                    started,
                );
                if let Ok(hbmp) = &result {
                    // SAFETY: phbmp is a caller-provided out-pointer; the shell owns the handle.
                    unsafe { *phbmp = *hbmp };
                    // SAFETY: pdwalpha is a caller-provided out-pointer.
                    unsafe { *pdwalpha = WTSAT_ARGB };
                }
                #[cfg(feature = "diagnostic-logs")]
                if result.is_ok() {
                    record_event(
                        Component::Thumbnail,
                        Stage::ComReturn,
                        Outcome::Completed,
                        Adapter::NotObserved,
                        elapsed_ms_since(started),
                    );
                } else {
                    record_shell_failure(
                        Component::Thumbnail,
                        Stage::ComReturn,
                        Adapter::NotObserved,
                        ErrorClass::Transient,
                        elapsed_ms_since(started),
                    );
                }
                result.map(|_| ())
            },
        )
    }
}

impl IInitializeWithStream_Impl for ThumbnailProvider_Impl {
    fn Initialize(&self, pstream: Ref<'_, IStream>, _grfmode: u32) -> windows::core::Result<()> {
        com_entry(
            "thumbnail IInitializeWithStream",
            || Err(e_fail()),
            || {
                let activation = self.this.source.borrow().token();
                let stream = pstream.ok()?.clone();
                let still_current = self.this.source.borrow().is_current(activation);
                if !still_current {
                    return Err(e_fail());
                }
                let retired = self.this.source.borrow_mut().initialize_stream(stream);
                *self.this.bytes.borrow_mut() = Arc::<[u8]>::from([]);
                self.this.oversize_stream_len.set(None);
                drop(retired);
                Ok(())
            },
        )
    }
}

impl IInitializeWithFile_Impl for ThumbnailProvider_Impl {
    fn Initialize(&self, pszfilepath: &PCWSTR, _grfmode: u32) -> windows::core::Result<()> {
        com_entry(
            "thumbnail IInitializeWithFile",
            || Err(e_fail()),
            || {
                if pszfilepath.is_null() {
                    return Err(e_pointer());
                }
                // SAFETY: COM supplies `pszfilepath` as a NUL-terminated wide path.
                let path = std::ffi::OsString::from_wide(unsafe { pszfilepath.as_wide() });
                self.this.initialize_path(PathBuf::from(path));
                Ok(())
            },
        )
    }
}

impl IInitializeWithItem_Impl for ThumbnailProvider_Impl {
    fn Initialize(&self, psi: Ref<'_, IShellItem>, _grfmode: u32) -> windows::core::Result<()> {
        com_entry(
            "thumbnail IInitializeWithItem",
            || Err(e_fail()),
            || {
                let activation = self.this.source.borrow().token();
                let item = psi.ok()?;
                let path = super::shell_item_path(item)?;
                let still_current = self.this.source.borrow().is_current(activation);
                if !still_current {
                    return Err(e_fail());
                }
                self.this.initialize_path(path);
                Ok(())
            },
        )
    }
}

impl IClassFactory_Impl for ThumbnailProvider_Impl {
    fn CreateInstance(
        &self,
        punkouter: Ref<'_, IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut std::ffi::c_void,
    ) -> windows::core::Result<()> {
        com_entry(
            "thumbnail IClassFactory::CreateInstance",
            || Err(e_fail()),
            || {
                if ppvobject.is_null() {
                    return Err(e_pointer());
                }
                // SAFETY: ppvobject is a checked non-null out-parameter owned by the caller.
                unsafe { *ppvobject = std::ptr::null_mut() };
                if riid.is_null() {
                    return Err(e_pointer());
                }
                if !punkouter.is_null() {
                    return Err(windows::core::Error::from_hresult(CLASS_E_NOAGGREGATION));
                }
                let provider = ThumbnailProvider::new();
                let unknown: IUnknown = provider.into();
                // SAFETY: `riid` and `ppvobject` are COM-supplied; `query` follows the
                // QueryInterface ABI.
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
        super::lock_server(flock.as_bool());
        Ok(())
    }
}

#[cfg(test)]
mod tests;
