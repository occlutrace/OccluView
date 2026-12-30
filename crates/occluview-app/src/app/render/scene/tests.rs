//! Scene tests split by scenario: input, diagnostics, pane camera and paint.

mod input;
mod input_diagnostics;
mod pane_camera;
mod pane_paint;
mod remove_guard;

#[test]
fn the_3d_view_takes_the_pointer_and_no_tab_stop() {
    let sense = super::viewport_sense(true);

    assert!(sense.senses_click() && sense.senses_drag());
    assert!(!sense.is_focusable(), "a focused view would show no focus");
}
