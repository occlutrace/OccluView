use windows::Win32::UI::Shell::IPreviewHandler;
use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, WINDOW_EX_STYLE, WINDOW_STYLE};
use windows::core::{ComObject, Interface};

use super::*;

#[test]
fn auto_repeat_key_messages_are_recognized() {
    assert!(
        is_auto_repeat(LPARAM(1 << 30)),
        "bit 30 marks an auto-repeat"
    );
    assert!(
        !is_auto_repeat(LPARAM(0)),
        "the first key-down is not a repeat"
    );
}

#[test]
fn mouse_messages_decode_signed_point_and_wheel_delta() {
    let x = u32::from(u16::from_ne_bytes((-3_i16).to_ne_bytes()));
    let y = u32::from(u16::from_ne_bytes((-1_i16).to_ne_bytes()));
    let packed = isize::try_from(x | (y << 16)).expect("packed coordinates fit an LPARAM");
    let point = point_from_lparam(LPARAM(packed));
    assert_eq!(
        (point.x, point.y),
        (-3, -1),
        "both coordinates keep their sign"
    );
    assert_eq!(
        wheel_delta_from_wparam(WPARAM(
            usize::try_from(120_u32 << 16).expect("wheel delta fits")
        ),),
        120
    );
    assert_eq!(
        wheel_delta_from_wparam(WPARAM(
            usize::try_from(0xFF88_u32 << 16).expect("wheel delta fits")
        ),),
        -120,
        "a negative wheel delta keeps its sign"
    );
}

#[test]
fn window_callback_survives_the_hosts_final_release() {
    let object = ComObject::new(PreviewHandler::new());
    let interface = object.to_interface::<IPreviewHandler>();
    let weak = interface.downgrade().expect("weak preview reference");
    *object.owner.borrow_mut() = weak.clone();
    // SAFETY: STATIC is a built-in window class; no pointers are passed to it.
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            windows::core::w!("STATIC"),
            windows::core::w!("OccluView lifetime test"),
            WINDOW_STYLE::default(),
            0,
            0,
            1,
            1,
            None,
            None,
            None,
            None,
        )
    }
    .expect("window");
    object.preview_hwnd.set(hwnd);
    // SAFETY: the slot is owned by this window and points to the live handler.
    unsafe {
        SetWindowLongPtrW(
            hwnd,
            GWLP_USERDATA,
            std::ptr::from_ref::<PreviewHandler>(&object) as isize,
        )
    };
    let callback = preview_handler_from_hwnd(hwnd).expect("window's owned callback");
    drop(interface);
    drop(object);
    assert!(
        weak.upgrade().is_some(),
        "host release must not free an active callback"
    );
    callback.destroy_preview_window();
    assert!(!window_owns_handler(
        hwnd,
        std::ptr::from_ref::<PreviewHandler>(&callback)
    ));
    drop(callback);
    assert!(
        weak.upgrade().is_none(),
        "the final callback releases the allocation"
    );
}
