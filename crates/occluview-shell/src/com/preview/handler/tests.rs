//! Tests for the preview handler COM interfaces, stream limits, and window ownership.

use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::rc::Rc;

use windows::Win32::Foundation::{CLASS_E_NOAGGREGATION, E_FAIL, E_POINTER};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemAlloc, CoUninitialize, IBindCtx,
    IClassFactory, ISequentialStream_Impl, IStream, IStream_Impl, LOCKTYPE, STATFLAG, STATSTG,
    STGC, STREAM_SEEK,
};
use windows::Win32::System::Ole::IObjectWithSite;
use windows::Win32::System::SystemServices::SFGAO_FLAGS;
use windows::Win32::UI::Shell::{
    IPreviewHandler, IShellItem, IShellItem_Impl, SHCreateItemFromParsingName, SIGDN,
};
use windows::core::{ComObject, GUID, HRESULT, IUnknown, Interface, PCWSTR, PWSTR, Ref, w};

use crate::com::{ThumbnailProvider, e_notimpl};

use super::*;

#[implement(IShellItem, Agile = false)]
struct ReentrantItem {
    initialize_new_source: Rc<dyn Fn()>,
}

impl IShellItem_Impl for ReentrantItem_Impl {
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
        (self.this.initialize_new_source)();
        let path = [111_u16, 108, 100, 46, 111, 98, 106, 0];
        // SAFETY: COM allocation holds all UTF-16 units, including NUL.
        let allocation = unsafe { CoTaskMemAlloc(std::mem::size_of_val(&path)) }.cast::<u16>();
        if allocation.is_null() {
            return Err(e_fail());
        }
        // SAFETY: the allocation is writable and disjoint from the stack path.
        unsafe { std::ptr::copy_nonoverlapping(path.as_ptr(), allocation, path.len()) };
        Ok(PWSTR(allocation))
    }

    fn GetAttributes(&self, _mask: SFGAO_FLAGS) -> windows::core::Result<SFGAO_FLAGS> {
        Err(e_notimpl())
    }

    fn Compare(&self, _item: Ref<'_, IShellItem>, _hint: u32) -> windows::core::Result<i32> {
        Err(e_notimpl())
    }
}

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

#[implement(IStream)]
struct OversizeStream;

impl ISequentialStream_Impl for OversizeStream_Impl {
    fn Read(&self, _pv: *mut std::ffi::c_void, _cb: u32, _pcbread: *mut u32) -> HRESULT {
        e_notimpl().code()
    }

    fn Write(&self, _pv: *const std::ffi::c_void, _cb: u32, _pcbwritten: *mut u32) -> HRESULT {
        e_notimpl().code()
    }
}

impl IStream_Impl for OversizeStream_Impl {
    fn Seek(
        &self,
        _dlibmove: i64,
        _dworigin: STREAM_SEEK,
        _plibnewposition: *mut u64,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn SetSize(&self, _libnewsize: u64) -> windows::core::Result<()> {
        Err(e_notimpl())
    }

    fn CopyTo(
        &self,
        _pstm: Ref<'_, IStream>,
        _cb: u64,
        _pcbread: *mut u64,
        _pcbwritten: *mut u64,
    ) -> windows::core::Result<()> {
        Err(e_notimpl())
    }

    fn Commit(&self, _grfcommitflags: &STGC) -> windows::core::Result<()> {
        Err(e_notimpl())
    }

    fn Revert(&self) -> windows::core::Result<()> {
        Err(e_notimpl())
    }

    fn LockRegion(
        &self,
        _liboffset: u64,
        _cb: u64,
        _dwlocktype: &LOCKTYPE,
    ) -> windows::core::Result<()> {
        Err(e_notimpl())
    }

    fn UnlockRegion(
        &self,
        _liboffset: u64,
        _cb: u64,
        _dwlocktype: u32,
    ) -> windows::core::Result<()> {
        Err(e_notimpl())
    }

    fn Stat(&self, pstatstg: *mut STATSTG, _grfstatflag: &STATFLAG) -> windows::core::Result<()> {
        // SAFETY: the caller passes a writable STATSTG out-parameter.
        unsafe {
            (*pstatstg).cbSize =
                (occluview_thumbnail::render_thumb::MAX_THUMBNAIL_INPUT_BYTES as u64) + 1;
        }
        Ok(())
    }

    fn Clone(&self) -> windows::core::Result<IStream> {
        Err(e_notimpl())
    }
}

#[test]
fn an_over_cap_stream_renders_a_placeholder_without_a_scene_error() {
    let handler = PreviewHandler::new();
    let stream: IStream = OversizeStream.into();
    let _ = handler.source.borrow_mut().initialize_stream(stream);
    let pixels = handler
        .render_preview_pixels([16, 16], [0.0, 0.0, 0.0, 1.0], [0, 0, 0, 255])
        .expect("over-cap stream returns its placeholder");
    assert_eq!(pixels.len(), 16 * 16 * 4);
    assert!(handler.preview_scene.borrow().is_none());
    assert!(handler.oversize_stream_len.get().is_some());
}

#[test]
fn initialize_with_item_rejects_a_null_display_name() {
    let handler = ComObject::new(PreviewHandler::new());
    let initialize: IInitializeWithItem = handler.to_interface();
    let item: IShellItem = NullNameItem.into();
    // SAFETY: both interfaces stay live during the call.
    assert!(unsafe { initialize.Initialize(&item, 0) }.is_err());
    assert!(handler.source.borrow().path().is_none());
}

#[test]
fn create_instance_rejects_a_null_interface_id() {
    let factory: IClassFactory = PreviewHandler::new().into();
    let aggregate: IUnknown = PreviewHandler::new().into();
    let mut out = std::ptr::NonNull::<std::ffi::c_void>::dangling().as_ptr();
    // SAFETY: the factory and aggregate stay live; `out` is a writable slot.
    let hr = unsafe {
        (Interface::vtable(&factory).CreateInstance)(
            Interface::as_raw(&factory),
            aggregate.as_raw(),
            std::ptr::null(),
            &mut out,
        )
    };
    assert_eq!(hr, E_POINTER);
    assert!(out.is_null());
}

#[test]
fn reentrant_item_initialization_preserves_the_newer_source() {
    let handler = ComObject::new(PreviewHandler::new());
    let file: IInitializeWithFile = handler.to_interface();
    let item: IShellItem = ReentrantItem {
        initialize_new_source: Rc::new(move || {
            // SAFETY: the interface and NUL-terminated literal remain live.
            unsafe { file.Initialize(w!("new.obj"), 0) }.expect("nested initialization");
        }),
    }
    .into();
    let initialize: IInitializeWithItem = handler.to_interface();
    // SAFETY: both interfaces stay live during the synchronous callback.
    assert!(unsafe { initialize.Initialize(&item, 0) }.is_err());
    assert_eq!(
        handler.source.borrow().path(),
        Some(std::path::Path::new("new.obj"))
    );
}

#[test]
fn initialize_with_file_rejects_a_null_path() {
    let object = ComObject::new(PreviewHandler::new());
    let initialize: IInitializeWithFile = object.to_interface();
    // SAFETY: null is the rejected input under test.
    assert!(unsafe { initialize.Initialize(&PCWSTR::null(), 0) }.is_err());
    assert!(object.source.borrow().path().is_none());
}

struct Apartment;

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: the guard is created only after successful COM initialization.
        unsafe { CoUninitialize() };
    }
}

#[test]
fn item_initialization_preserves_unpaired_filename_code_units() {
    // SAFETY: this test initializes and balances COM on its own thread.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .expect("COM apartment");
    let _apartment = Apartment;
    let directory =
        std::env::temp_dir().join(format!("occluview-shell-item-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("directory");
    let name = std::ffi::OsString::from_wide(&[0xd800, 0x2e, 0x6f, 0x62, 0x6a]);
    let path = directory.join(name);
    std::fs::write(&path, b"v 0 0 0\n").expect("filename with an unpaired surrogate");
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: the path is NUL-terminated and valid for this call.
    let item: IShellItem =
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }.expect("shell item");
    let preview_object = ComObject::new(PreviewHandler::new());
    let preview: IInitializeWithItem = preview_object.to_interface();
    let thumbnail: IInitializeWithItem = ThumbnailProvider::new().into();
    // SAFETY: both interfaces and the item remain live through initialization.
    unsafe { preview.Initialize(&item, 0) }.expect("preview accepts OS filename");
    assert_eq!(
        preview_object.source.borrow().path(),
        Some(path.as_path()),
        "preview initialization must keep the OS filename units"
    );
    // SAFETY: both interfaces and the item remain live through initialization.
    unsafe { thumbnail.Initialize(&item, 0) }.expect("thumbnail accepts OS filename");
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_dir(directory);
}

#[test]
fn create_instance_nulls_the_out_pointer_when_it_rejects_aggregation() {
    let factory: IClassFactory = PreviewHandler::new().into();
    let aggregate: IUnknown = PreviewHandler::new().into();
    let mut out = std::ptr::NonNull::<std::ffi::c_void>::dangling().as_ptr();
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

#[test]
fn pointer_mapping_uses_the_render_cap_for_an_oversized_pane() {
    let handler = PreviewHandler::new();
    *handler.rect.borrow_mut() = windows::Win32::Foundation::RECT {
        left: 0,
        top: 0,
        right: 3000,
        bottom: 1000,
    };
    assert_eq!(handler.preview_size_u16(), [2048, 1000]);
}

#[test]
fn an_oversized_pane_fills_the_strips_the_render_cap_leaves() {
    let rects = uncovered_preview_rects(3000, 2500, 2048, 2048);
    let uncovered: u32 = rects
        .iter()
        .map(|rect| {
            (rect.right - rect.left).unsigned_abs() * (rect.bottom - rect.top).unsigned_abs()
        })
        .sum();
    assert_eq!(
        uncovered,
        3000 * 2500 - 2048 * 2048,
        "every pixel outside the capped frame must be filled"
    );
    assert!(
        uncovered_preview_rects(800, 600, 800, 600).is_empty(),
        "a frame that covers the pane leaves nothing to fill"
    );
    assert_eq!(
        uncovered_preview_rects(3000, 1000, 2048, 1000),
        vec![windows::Win32::Foundation::RECT {
            left: 2048,
            top: 0,
            right: 3000,
            bottom: 1000
        }],
        "a width-capped frame leaves only the right strip"
    );
    assert_eq!(
        uncovered_preview_rects(1000, 3000, 1000, 2048),
        vec![windows::Win32::Foundation::RECT {
            left: 0,
            top: 2048,
            right: 1000,
            bottom: 3000
        }],
        "a height-capped frame leaves only the bottom strip"
    );
}

#[test]
fn get_site_without_a_site_nulls_the_out_pointer() {
    let handler = ComObject::new(PreviewHandler::new());
    let site: IObjectWithSite = handler.to_interface();
    let mut out = std::ptr::NonNull::<std::ffi::c_void>::dangling().as_ptr();
    // SAFETY: the site interface stays live and each `out` slot is writable.
    let hr = unsafe {
        (Interface::vtable(&site).GetSite)(Interface::as_raw(&site), &IUnknown::IID, &mut out)
    };
    assert_eq!(hr, E_FAIL);
    assert!(out.is_null());

    let mut out = std::ptr::NonNull::<std::ffi::c_void>::dangling().as_ptr();
    // SAFETY: the site interface stays live and `out` is a writable slot.
    let hr = unsafe {
        (Interface::vtable(&site).GetSite)(Interface::as_raw(&site), std::ptr::null(), &mut out)
    };
    assert_eq!(hr, E_POINTER);
    assert!(out.is_null());
}

#[test]
fn set_window_keeps_the_previous_parent_when_reparenting_fails() {
    let handler = ComObject::new(PreviewHandler::new());
    handler
        .preview_hwnd
        .set(windows::Win32::Foundation::HWND(2));
    let preview: IPreviewHandler = handler.to_interface();
    // SAFETY: the preview interface and handler stay live for the duration of the call.
    let result = unsafe {
        preview.SetWindow(
            windows::Win32::Foundation::HWND(1),
            &windows::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: 10,
                bottom: 10,
            },
        )
    };
    assert!(result.is_err());
    assert!(handler.parent_hwnd.get().0.is_null());
}

#[test]
fn preview_size_saturates_an_extreme_rectangle() {
    let handler = PreviewHandler::new();
    *handler.rect.borrow_mut() = windows::Win32::Foundation::RECT {
        left: i32::MIN,
        top: i32::MIN,
        right: i32::MAX,
        bottom: i32::MAX,
    };
    assert_eq!(handler.preview_size_u16(), [2048, 2048]);
}

#[test]
fn extreme_pane_rectangle_is_clamped_to_i32_window_dimensions() {
    let handler = PreviewHandler::new();
    *handler.rect.borrow_mut() = windows::Win32::Foundation::RECT {
        left: i32::MIN,
        top: i32::MIN,
        right: i32::MAX,
        bottom: i32::MAX,
    };
    assert_eq!(handler.preview_size(), (i32::MAX as u32, i32::MAX as u32));
}

#[test]
fn an_expired_preview_stream_deadline_returns_timed_out() {
    let stream: IStream = OversizeStream.into();
    let deadline = std::time::Instant::now()
        .checked_sub(std::time::Duration::from_secs(1))
        .expect("monotonic clock has elapsed");
    let result = read_preview_stream_until(&stream, deadline)
        .expect("an expired deadline is not an I/O error");
    assert_eq!(result, StreamRead::TimedOut);
}

#[test]
fn initializing_a_source_clears_a_stale_drag() {
    let handler = PreviewHandler::new();
    handler.begin_drag(PreviewDragMode::Orbit, POINT { x: 0, y: 0 });
    handler.drag_moved.set(true);
    handler.initialize_path(std::path::PathBuf::from("next.obj"));
    assert_eq!(handler.drag_mode.get(), PreviewDragMode::None);
    assert!(!handler.drag_moved.get());
}
