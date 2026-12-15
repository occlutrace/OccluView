//! `IThumbnailProvider` for one Explorer thumbnail request.
//!
//! Stream bytes are read once at `GetThumbnail`; one activation answers one request.

use std::os::windows::ffi::OsStringExt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
#[cfg(feature = "diagnostic-logs")]
use std::time::Instant;
use windows::core::{implement, Interface, Ref, BOOL, GUID, IUnknown, PCWSTR};
use windows::Win32::Foundation::CLASS_E_NOAGGREGATION;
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

use occluview_render::ThumbnailSpec;
use occluview_thumbnail::render_thumb::{
    placeholder_for_oversize_input, reserve_thumbnail_stream_job_for_request,
    try_render_thumbnail_file_with_request, try_render_thumbnail_shared_with_reservation,
    ThumbnailAttempt, ThumbnailRenderRequest, DEFAULT_THUMBNAIL_TIMEOUT,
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

/// COM thumbnail provider for one shell request; not agile, so one apartment thread.
#[implement(
    IThumbnailProvider,
    IInitializeWithFile,
    IInitializeWithItem,
    IInitializeWithStream,
    IClassFactory,
    Agile = false
)]
pub struct ThumbnailProvider {
    /// Bytes read at `GetThumbnail` time; empty for file-backed paths.
    bytes: std::cell::RefCell<Arc<[u8]>>,
    source: std::cell::RefCell<DeferredSource<IStream>>,
    /// Length of an over-cap stream; `Some` renders a placeholder.
    oversize_stream_len: std::cell::Cell<Option<usize>>,
}

/// Clears the captured stream bytes on drop while its activation is current.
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
        // Only the activation that installed these bytes may clear them.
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
    /// Create a provider with no staged source; it counts toward `DllCanUnloadNow` until dropped.
    pub fn new() -> Self {
        ACTIVE_COM_OBJECTS.fetch_add(1, Ordering::AcqRel);
        Self {
            bytes: std::cell::RefCell::new(Arc::<[u8]>::from([])),
            source: std::cell::RefCell::new(DeferredSource::default()),
            oversize_stream_len: std::cell::Cell::new(None),
        }
    }

    /// Render a square of edge `size` clamped to `1..=MAX_OFFSCREEN_EDGE`; a failure returns an error HRESULT.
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

    /// RGBA pixels for a `spec.size_px` square, or a transient failure; a render panic is caught.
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

    /// Produce a thumbnail from the staged path or stream; a read failure is transient.
    fn render_attempt(&self, spec: ThumbnailSpec) -> ThumbnailAttempt {
        let request = ThumbnailRenderRequest::new(DEFAULT_THUMBNAIL_TIMEOUT);
        if let Some(byte_len) = self.oversize_stream_len.get() {
            return ThumbnailAttempt::Bitmap(placeholder_for_oversize_input(spec, byte_len));
        }
        // Bind the path first: `ensure_stream_bytes` borrows `source` mutably.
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

        // A stream Release can reenter Initialize/Unload, so fence again.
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

    /// Read the pending shell stream into shared bytes; `Ok(None)` means no bytes and no verdict.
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

        // End the source borrow before any external COM call, which can reenter.
        let pending = self.source.borrow_mut().take_pending_stream();
        let Some((stream, _extension, taken_activation)) = pending else {
            return Ok(None);
        };
        if taken_activation != activation {
            return Ok(None);
        }

        let stream_result = stream::rewind_and_read_until(&stream, request.response_deadline());

        // A reentrant activation may have completed during the external calls.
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
                // Empty bytes plus the stored length send the caller to the placeholder.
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
                // SAFETY: both pointers were checked non-null and are caller-owned out-slots.
                unsafe {
                    *phbmp = HBITMAP::default();
                    *pdwalpha = WTS_ALPHATYPE::default();
                }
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
                // No RefCell is held across `Ref::ok`.
                let activation = self.this.source.borrow().token();
                let stream = pstream.ok()?.clone();
                let still_current = self.this.source.borrow().is_current(activation);
                if !still_current {
                    return Err(e_fail());
                }
                let retired = self.this.source.borrow_mut().initialize_stream(stream);
                *self.this.bytes.borrow_mut() = Arc::<[u8]>::from([]);
                self.this.oversize_stream_len.set(None);
                // Drop the retired reference after the borrow ends; Release can reenter.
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
                // SAFETY: `GetDisplayName` returns a CoTaskMem UTF-16 path; copy before freeing.
                let path_ptr = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH)? };
                if path_ptr.is_null() {
                    return Err(e_fail());
                }
                let path = std::ffi::OsString::from_wide(unsafe { path_ptr.as_wide() });
                // SAFETY: freeing the COM-owned pointer returned by GetDisplayName.
                unsafe { CoTaskMemFree(Some(path_ptr.as_ptr().cast())) };
                let still_current = self.this.source.borrow().is_current(activation);
                if !still_current {
                    return Err(e_fail());
                }
                self.this.initialize_path(PathBuf::from(path));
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
                // SAFETY: `riid` and `ppvobject` are COM-supplied; `query` follows the QueryInterface ABI.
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
mod tests {
    use super::*;
    use windows::core::{ComObject, Interface, PWSTR};
    use windows::Win32::System::Com::IBindCtx;
    use windows::Win32::System::SystemServices::SFGAO_FLAGS;
    use windows::Win32::UI::Shell::{IShellItem_Impl, SIGDN};

    use crate::com::e_notimpl;

    #[implement(IShellItem, Agile = false)]
    struct NullNameItem;

    impl IShellItem_Impl for NullNameItem_Impl {
        fn BindToHandler(
            &self,
            _pbc: Ref<'_, IBindCtx>,
            _bhid: *const GUID,
            _riid: *const GUID,
            _ppv: *mut *mut std::ffi::c_void,
        ) -> windows::core::Result<()> {
            Err(e_notimpl())
        }

        fn GetParent(&self) -> windows::core::Result<IShellItem> {
            Err(e_notimpl())
        }

        fn GetDisplayName(&self, _name: SIGDN) -> windows::core::Result<PWSTR> {
            Ok(PWSTR(std::ptr::null_mut()))
        }

        fn GetAttributes(&self, _mask: SFGAO_FLAGS) -> windows::core::Result<SFGAO_FLAGS> {
            Err(e_notimpl())
        }

        fn Compare(&self, _item: Ref<'_, IShellItem>, _hint: u32) -> windows::core::Result<i32> {
            Err(e_notimpl())
        }
    }

    #[test]
    fn thumbnail_initialize_with_item_rejects_a_null_display_name() {
        let provider = ComObject::new(ThumbnailProvider::new());
        let initialize: IInitializeWithItem = provider.to_interface();
        let item: IShellItem = NullNameItem.into();
        // SAFETY: both interfaces stay live during the call.
        assert!(unsafe { initialize.Initialize(&item, 0) }.is_err());
        assert!(provider.source.borrow().path().is_none());
    }

    #[test]
    fn thumbnail_initialize_with_file_rejects_a_null_path() {
        let provider = ComObject::new(ThumbnailProvider::new());
        let initialize: IInitializeWithFile = provider.to_interface();
        // SAFETY: null is the rejected input under test.
        assert!(unsafe { initialize.Initialize(&PCWSTR::null(), 0) }.is_err());
        assert!(provider.source.borrow().path().is_none());
    }

    #[test]
    fn thumbnail_get_thumbnail_failure_clears_out_parameters() {
        let provider = ComObject::new(ThumbnailProvider::new());
        let thumbnail: IThumbnailProvider = provider.to_interface();
        let mut hbmp = HBITMAP(std::ptr::NonNull::<std::ffi::c_void>::dangling().as_ptr());
        let mut alpha = WTSAT_ARGB;
        // SAFETY: the interface stays live and both slots are writable out-parameters.
        let result = unsafe { thumbnail.GetThumbnail(64, &mut hbmp, &mut alpha) };
        assert!(result.is_err());
        assert!(hbmp.0.is_null());
        assert_eq!(alpha, WTS_ALPHATYPE::default());
    }

    #[test]
    fn thumbnail_create_instance_rejects_a_null_interface_id_and_clears_the_out_pointer() {
        let factory: IClassFactory = ThumbnailProvider::new().into();
        let aggregate: IUnknown = ThumbnailProvider::new().into();
        let mut out = std::ptr::NonNull::<std::ffi::c_void>::dangling().as_ptr();
        // SAFETY: the factory stays live; `out` is a writable slot.
        let hr = unsafe {
            (Interface::vtable(&factory).CreateInstance)(
                Interface::as_raw(&factory),
                std::ptr::null_mut(),
                std::ptr::null(),
                &mut out,
            )
        };
        assert_eq!(hr, windows::Win32::Foundation::E_POINTER);
        assert!(out.is_null());

        out = std::ptr::NonNull::<std::ffi::c_void>::dangling().as_ptr();
        // SAFETY: the factory and aggregate stay live; `out` is a writable slot.
        let hr = unsafe {
            (Interface::vtable(&factory).CreateInstance)(
                Interface::as_raw(&factory),
                aggregate.as_raw(),
                &IUnknown::IID,
                &mut out,
            )
        };
        assert_eq!(hr, CLASS_E_NOAGGREGATION);
        assert!(out.is_null());
    }
}
