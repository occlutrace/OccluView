use std::sync::atomic::Ordering;

use windows::Win32::Foundation::E_POINTER;
use windows::Win32::System::Com::IClassFactory;
use windows::core::{BOOL, GUID, HSTRING};

use super::{
    DllGetClassObject, OCCLUVIEW_PREVIEW_CLSID, OCCLUVIEW_PREVIEW_GUID, OCCLUVIEW_THUMBNAIL_CLSID,
    OCCLUVIEW_THUMBNAIL_GUID, SERVER_LOCKS, ThumbnailProvider, com_entry, sibling_path,
};

#[test]
fn dll_get_class_object_clears_the_out_pointer_on_rejected_arguments() {
    let mut out = std::ptr::NonNull::<std::ffi::c_void>::dangling().as_ptr();
    let hr = DllGetClassObject(std::ptr::null(), std::ptr::null(), &mut out);
    assert_eq!(hr, E_POINTER);
    assert!(out.is_null());
    let hr = DllGetClassObject(std::ptr::null(), std::ptr::null(), std::ptr::null_mut());
    assert_eq!(hr, E_POINTER);
}

#[test]
fn com_entry_returns_the_fallback_when_the_body_panics() {
    let value = com_entry("test::body_returns", || 0_u32, || 7);
    assert_eq!(value, 7, "a successful COM body returns its result");

    let caught = com_entry("test::body_panics", || 0_u32, || panic!("boom"));
    assert_eq!(caught, 0, "a COM entry converts a panic into its fallback");
}

#[test]
fn clsid_strings_match_the_guids_the_server_answers() {
    fn guid_from_clsid(clsid: &str) -> GUID {
        let digits: String = clsid.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        GUID::from_u128(u128::from_str_radix(&digits, 16).expect("32 hex digits"))
    }

    assert_eq!(
        guid_from_clsid(OCCLUVIEW_THUMBNAIL_CLSID),
        OCCLUVIEW_THUMBNAIL_GUID
    );
    assert_eq!(
        guid_from_clsid(OCCLUVIEW_PREVIEW_CLSID),
        OCCLUVIEW_PREVIEW_GUID
    );
    assert_ne!(OCCLUVIEW_THUMBNAIL_GUID, OCCLUVIEW_PREVIEW_GUID);
}

#[test]
fn thumbnail_server_lock_keeps_the_dll_loaded() {
    let factory: IClassFactory = ThumbnailProvider::new().into();
    let before = SERVER_LOCKS.load(Ordering::Acquire);
    // SAFETY: the object is live and the flag is a plain COM BOOL.
    unsafe { factory.LockServer(BOOL(1)) }.expect("lock server");
    assert_eq!(
        SERVER_LOCKS.load(Ordering::Acquire),
        before + 1,
        "LockServer(TRUE) must hold the DLL"
    );
    // SAFETY: the lock above is released exactly once.
    unsafe { factory.LockServer(BOOL(0)) }.expect("unlock server");
    assert_eq!(
        SERVER_LOCKS.load(Ordering::Acquire),
        before,
        "LockServer(FALSE) must release the lock"
    );
}

#[test]
fn sibling_path_returns_none_without_a_directory_separator() {
    assert_eq!(
        sibling_path(&HSTRING::from("occluview.exe"), "icon.ico"),
        None
    );
}
