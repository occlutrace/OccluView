//! Suppressed viewport drag tests: input arbitration gates align pointer gestures.

use super::*;

/// One pane owns the pointer gesture. A press the arbiter suppressed or captured for
/// another owner must not open an align drag even though the tool frame is drawn.
#[test]
fn a_suppressed_viewport_does_not_start_a_hand_drag() {
    let DragFixture {
        mut app,
        ctx,
        viewport: rect,
        press_at,
        modifiers,
        viewport_id,
        ..
    } = drag_fixture("align-drag-input-gate");
    drive_frame(&mut app, &ctx, rect, viewport_id, vec![]);

    let raw = egui::RawInput {
        screen_rect: Some(rect),
        events: vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::PointerMoved(press_at),
            pointer_button(press_at, true, modifiers),
        ],
        ..Default::default()
    };
    let mut consumed = false;
    ctx.run_ui(raw, |ui| {
        let response = ui.interact(rect, viewport_id, egui::Sense::click_and_drag());
        let frame_ctx = ui.ctx().clone();
        let mut scene = app.active_context().expect("live test scene");
        assert!(
            scene.input_allowed,
            "fixture: the pointer route is this pane before the gate is applied"
        );
        scene.input_allowed = false;
        consumed = scene.handle_align_drag(&response, &frame_ctx);
    })
    .drop_without_applying_deltas();

    assert!(
        !consumed,
        "a press the input arbiter did not route to this pane is not this tool's gesture"
    );
    assert!(
        app.workspace.scenes[0].tools.align.drag.is_none(),
        "a suppressed press must not begin an align drag"
    );
    assert_eq!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()[0]
            .transform,
        Affine3A::IDENTITY,
        "the scan must stay where it was"
    );
}
