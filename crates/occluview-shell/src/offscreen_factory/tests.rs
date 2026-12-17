use std::sync::Arc;

use super::{discard_shared_shell_offscreen, shared_shell_offscreen};

#[test]
fn the_shared_renderer_is_reused_until_it_is_discarded() {
    let _guard = occluview_core::test_support::acquire_render_test_guard("shell");
    let first = shared_shell_offscreen().expect("first renderer");
    let reused = shared_shell_offscreen().expect("reused renderer");
    assert!(
        Arc::ptr_eq(&first, &reused),
        "consecutive calls share one renderer"
    );

    discard_shared_shell_offscreen(&first);
    let replacement = shared_shell_offscreen().expect("replacement renderer");
    discard_shared_shell_offscreen(&first);
    let kept = shared_shell_offscreen().expect("kept renderer");
    assert!(
        Arc::ptr_eq(&replacement, &kept),
        "a stale handle must not retire the replacement"
    );
}
