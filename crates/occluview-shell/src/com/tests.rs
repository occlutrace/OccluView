use std::sync::atomic::Ordering;

use windows::core::BOOL;
use windows::Win32::System::Com::IClassFactory;

use super::{SERVER_LOCKS, ThumbnailProvider, com_entry};

#[test]
fn com_entry_returns_the_fallback_when_the_body_panics() {
    let value = com_entry("test::body_returns", || 0_u32, || 7);
    assert_eq!(value, 7, "a successful COM body returns its result");

    let caught = com_entry("test::body_panics", || 0_u32, || panic!("boom"));
    assert_eq!(caught, 0, "a COM entry converts a panic into its fallback");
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
