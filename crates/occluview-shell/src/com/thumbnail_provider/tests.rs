use super::*;
use windows::Win32::System::Com::IBindCtx;
use windows::Win32::System::SystemServices::SFGAO_FLAGS;
use windows::Win32::UI::Shell::{IShellItem_Impl, SIGDN};
use windows::core::{ComObject, Interface, PWSTR};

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
