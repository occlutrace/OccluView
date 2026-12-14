//! Preview child window: class registration, the wndproc message map, and the
//! `GWLP_USERDATA` back-pointer to the `PreviewHandler`.
//!
//! Right drag orbits, middle drag pans, the wheel zooms, and a middle click or a
//! double click without motion focuses a point. `F` fits the view, `W` toggles the
//! wireframe, and a right click without motion opens the context menu.
//! `WM_NCCREATE` stores the handler pointer; `PreviewHandler::destroy_preview_window`
//! and `WM_NCDESTROY` clear it.

use std::sync::OnceLock;

use windows::core::{w, HRESULT, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, SetFocus as SetKeyboardFocus,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, GetWindowLongPtrW, RegisterClassW, SetWindowLongPtrW, CREATESTRUCTW,
    CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, WM_CANCELMODE, WM_ERASEBKGND, WM_KEYDOWN,
    WM_LBUTTONDBLCLK, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCREATE,
    WM_NCDESTROY, WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SIZE, WNDCLASSW,
};

use crate::com::module::own_pinned_dll_module;
use crate::com::{com_entry, e_fail};

use super::handler::PreviewDragMode;
use super::PreviewHandler;

const VK_F: u32 = 0x46;
const VK_W: u32 = 0x57;

pub(super) const PREVIEW_WINDOW_CLASS_NAME: PCWSTR = w!("OccluViewPreviewPane");

static PREVIEW_WINDOW_CLASS: OnceLock<Result<(), HRESULT>> = OnceLock::new();

pub(super) fn ensure_preview_window_class() -> windows::core::Result<()> {
    let init = PREVIEW_WINDOW_CLASS.get_or_init(|| {
        let module = own_pinned_dll_module().map_err(|_| e_fail())?;
        let class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
            lpfnWndProc: Some(preview_window_proc),
            hInstance: HINSTANCE(module.0),
            lpszClassName: PREVIEW_WINDOW_CLASS_NAME,
            ..Default::default()
        };
        // SAFETY: the class structure is fully initialized for registration.
        let atom = unsafe { RegisterClassW(&class) };
        if atom == 0 {
            return Err(e_fail().code());
        }
        Ok(())
    });
    init.map_err(windows::core::Error::from_hresult)
}

/// Preview child wndproc; `com_entry` turns a panic into `LRESULT(0)`.
unsafe extern "system" fn preview_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    com_entry(
        "preview_window_proc",
        || LRESULT(0),
        // SAFETY: the closure runs in the same call; pointer parameters keep their contract.
        || unsafe { preview_window_proc_body(hwnd, message, wparam, lparam) },
    )
}

#[expect(clippy::too_many_lines, reason = "one arm per window message")]
unsafe fn preview_window_proc_body(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_NCCREATE => {
            let create = lparam.0 as *const CREATESTRUCTW;
            if create.is_null() {
                return LRESULT(0);
            }
            // SAFETY: WM_NCCREATE passes a valid CREATESTRUCTW, checked non-null above.
            let handler = unsafe { (*create).lpCreateParams };
            if handler.is_null() {
                return LRESULT(0);
            }
            // SAFETY: the create param is a stable pointer to PreviewHandler.
            unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, handler as isize) };
            return LRESULT(1);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            if let Some(handler) = preview_handler_from_hwnd(hwnd) {
                handler.paint_preview(hwnd);
                return LRESULT(0);
            }
        }
        WM_RBUTTONDOWN => {
            if let Some(handler) = preview_handler_from_hwnd(hwnd) {
                begin_pointer_drag(
                    &handler,
                    hwnd,
                    PreviewDragMode::Orbit,
                    point_from_lparam(lparam),
                );
                return LRESULT(0);
            }
        }
        WM_MBUTTONDOWN => {
            if let Some(handler) = preview_handler_from_hwnd(hwnd) {
                begin_pointer_drag(
                    &handler,
                    hwnd,
                    PreviewDragMode::Pan,
                    point_from_lparam(lparam),
                );
                return LRESULT(0);
            }
        }
        WM_MOUSEMOVE => {
            if let Some(handler) = preview_handler_from_hwnd(hwnd) {
                if handler.drag_mode.get() != PreviewDragMode::None {
                    let _ = handler.update_drag(point_from_lparam(lparam));
                    return LRESULT(0);
                }
            }
        }
        WM_RBUTTONUP => {
            if let Some(handler) = preview_handler_from_hwnd(hwnd) {
                let point = point_from_lparam(lparam);
                if !finish_pointer_drag(&handler) {
                    handler.show_context_menu(hwnd, point);
                }
                return LRESULT(0);
            }
        }
        WM_KEYDOWN => {
            if is_auto_repeat(lparam) {
                return LRESULT(0);
            }
            if let Some(handler) = preview_handler_from_hwnd(hwnd) {
                match wparam.0 as u32 {
                    VK_F => {
                        handler.key_fit_view(hwnd);
                        return LRESULT(0);
                    }
                    VK_W => {
                        handler.key_toggle_wireframe(hwnd);
                        return LRESULT(0);
                    }
                    _ => {}
                }
            }
        }
        WM_MBUTTONUP => {
            if let Some(handler) = preview_handler_from_hwnd(hwnd) {
                let point = point_from_lparam(lparam);
                if !finish_pointer_drag(&handler) {
                    let _ = handler.focus_preview_point(point);
                }
                return LRESULT(0);
            }
        }
        WM_LBUTTONDBLCLK => {
            if let Some(handler) = preview_handler_from_hwnd(hwnd) {
                let _ = handler.focus_preview_point(point_from_lparam(lparam));
                return LRESULT(0);
            }
        }
        WM_MOUSEWHEEL => {
            if let Some(handler) = preview_handler_from_hwnd(hwnd) {
                let delta = wheel_delta_from_wparam(wparam);
                let _ = handler.zoom_preview(f32::from(delta));
                return LRESULT(0);
            }
        }
        WM_SIZE => {
            if let Some(handler) = preview_handler_from_hwnd(hwnd) {
                if handler.preview_bitmap.borrow().is_some() {
                    let _ = handler.render_preview_now();
                }
                return LRESULT(0);
            }
        }
        WM_CANCELMODE => {
            if let Some(handler) = preview_handler_from_hwnd(hwnd) {
                handler.end_drag();
                handler.drag_moved.set(false);
                let _ = unsafe { ReleaseCapture() }; // SAFETY: set on this thread for this window.
                return LRESULT(0);
            }
        }
        WM_NCDESTROY => {
            // Clear both back-pointers so a later Unload cannot act on a reused handle.
            if let Some(handler) = preview_handler_from_hwnd(hwnd) {
                if handler.preview_hwnd.get() == hwnd {
                    handler.preview_hwnd.set(HWND::default());
                }
            }
            // SAFETY: clearing the slot this wndproc set at WM_NCCREATE.
            unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) };
        }
        _ => {}
    }
    // SAFETY: forwarding an unhandled message with this wndproc's own parameters.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// Whether `hwnd` still carries `handler` as its back-pointer. Only the pointer is compared.
pub(super) fn window_owns_handler(hwnd: HWND, handler: *const PreviewHandler) -> bool {
    // SAFETY: reads the back-pointer slot this module sets at WM_NCCREATE.
    let stored = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const PreviewHandler };
    !stored.is_null() && std::ptr::eq(stored, handler)
}

fn preview_handler_from_hwnd(hwnd: HWND) -> Option<windows::core::ComObject<PreviewHandler>> {
    // SAFETY: GWLP_USERDATA stores the raw PreviewHandler pointer set at WM_NCCREATE time.
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const PreviewHandler };
    if ptr.is_null() {
        None
    } else {
        // SAFETY: the slot names a live handler; Drop clears it before freeing.
        let handler = unsafe { &*ptr };
        let interface = handler.owner.borrow().upgrade()?;
        windows::core::ComObject::cast_from(&interface).ok()
    }
}

/// Start a pointer drag and give the preview child focus and capture.
fn begin_pointer_drag(handler: &PreviewHandler, hwnd: HWND, mode: PreviewDragMode, point: POINT) {
    handler.begin_drag(mode, point);
    // SAFETY: `hwnd` is the live preview child; focus and capture act on it only.
    let _ = unsafe { SetKeyboardFocus(Some(hwnd)) };
    unsafe { SetCapture(hwnd) }; // SAFETY: released on the owning thread.
}

/// End a pointer drag and report whether the pointer moved since it began.
fn finish_pointer_drag(handler: &PreviewHandler) -> bool {
    let dragged = handler.drag_moved.get();
    handler.end_drag();
    let _ = unsafe { ReleaseCapture() }; // SAFETY: set on this thread for this window.
    dragged
}

/// Whether a key message marks an OS auto-repeat.
fn is_auto_repeat(lparam: LPARAM) -> bool {
    lparam.0 & (1_isize << 30) != 0
}

#[expect(clippy::cast_sign_loss, reason = "LPARAM packs two signed coordinates")]
fn point_from_lparam(lparam: LPARAM) -> POINT {
    let bits = lparam.0 as u32;
    POINT {
        x: i32::from((bits & 0xFFFF) as i16),
        y: i32::from(((bits >> 16) & 0xFFFF) as i16),
    }
}

fn wheel_delta_from_wparam(wparam: WPARAM) -> i16 {
    let bits = wparam.0 as u32;
    ((bits >> 16) & 0xFFFF) as i16
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::{ComObject, Interface};
    use windows::Win32::UI::Shell::IPreviewHandler;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, WINDOW_EX_STYLE, WINDOW_STYLE,
    };

    #[test]
    fn auto_repeat_key_messages_are_recognized() {
        assert!(is_auto_repeat(LPARAM(1 << 30)), "bit 30 marks an auto-repeat");
        assert!(!is_auto_repeat(LPARAM(0)), "the first key-down is not a repeat");
    }

    #[test]
    fn mouse_messages_decode_signed_point_and_wheel_delta() {
        let x = u32::from(u16::from_ne_bytes((-3_i16).to_ne_bytes()));
        let y = u32::from(u16::from_ne_bytes((-1_i16).to_ne_bytes()));
        let packed = isize::try_from(x | (y << 16)).expect("packed coordinates fit an LPARAM");
        let point = point_from_lparam(LPARAM(packed));
        assert_eq!((point.x, point.y), (-3, -1), "both coordinates keep their sign");
        assert_eq!(
            wheel_delta_from_wparam(
                WPARAM(usize::try_from(120_u32 << 16).expect("wheel delta fits")),
            ),
            120
        );
        assert_eq!(
            wheel_delta_from_wparam(
                WPARAM(usize::try_from(0xFF88_u32 << 16).expect("wheel delta fits")),
            ),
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
}
