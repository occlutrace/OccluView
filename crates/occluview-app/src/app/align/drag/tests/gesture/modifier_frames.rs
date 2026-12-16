use super::*;

fn plain_then_ctrl_turn_in_one_frame() {
    let DragFixture {
        mut app,
        ctx,
        viewport: rect,
        press_at,
        modifiers: ctrl,
        viewport_id,
        ..
    } = drag_fixture("translate-before-ctrl-same-batch");
    drive_frame(&mut app, &ctx, rect, viewport_id, vec![]);
    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::ModifiersChanged(egui::Modifiers::NONE),
            egui::Event::PointerMoved(press_at),
            pointer_button(press_at, true, egui::Modifiers::NONE),
        ],
    ));
    let drag = app.workspace.scenes[0]
        .tools
        .align
        .drag
        .expect("surface press opens drag");
    let camera = app.workspace.scenes[0].render.camera.expect("camera");
    let plain_motion = egui::vec2(16.0, 8.0);
    let turn_motion = egui::vec2(48.0, -18.0);
    let after_plain = press_at + plain_motion;
    let after_turn = after_plain + turn_motion;
    let expected_centre = drag.start.transform_point3(FIXTURE_CENTRE)
        + expected_free_translation(&camera, rect, plain_motion);
    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::PointerMoved(after_plain),
            egui::Event::ModifiersChanged(ctrl),
            egui::Event::PointerMoved(after_turn),
            pointer_button(after_turn, false, ctrl),
        ],
    ));
    let moved = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()[0]
        .transform;
    assert!(
        (moved.transform_point3(FIXTURE_CENTRE) - expected_centre).length() < 1e-2,
        "the first movement must translate before the later Ctrl turn"
    );
    assert_eq!(
        app.workspace.scenes[0].document.edit_mode.undo_len(),
        1,
        "the whole gesture is one undo step"
    );
}

fn ctrl_turn_then_plain_move_in_one_frame() {
    let DragFixture {
        mut app,
        ctx,
        viewport: rect,
        press_at,
        modifiers: ctrl,
        viewport_id,
        ..
    } = drag_fixture("ctrl-before-translation-same-batch");
    drive_frame(&mut app, &ctx, rect, viewport_id, vec![]);
    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::ModifiersChanged(ctrl),
            egui::Event::PointerMoved(press_at),
            pointer_button(press_at, true, ctrl),
        ],
    ));
    let drag = app.workspace.scenes[0]
        .tools
        .align
        .drag
        .expect("surface press opens drag");
    let camera = app.workspace.scenes[0].render.camera.expect("camera");
    let turn_motion = egui::vec2(46.0, 22.0);
    let plain_motion = egui::vec2(-14.0, 11.0);
    let after_turn = press_at + turn_motion;
    let after_plain = after_turn + plain_motion;
    let expected_centre = drag.start.transform_point3(FIXTURE_CENTRE)
        + expected_free_translation(&camera, rect, plain_motion);
    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::PointerMoved(after_turn),
            egui::Event::ModifiersChanged(egui::Modifiers::NONE),
            egui::Event::PointerMoved(after_plain),
            pointer_button(after_plain, false, egui::Modifiers::NONE),
        ],
    ));
    let moved = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()[0]
        .transform;
    assert!(
        (moved.transform_point3(FIXTURE_CENTRE) - expected_centre).length() < 1e-2,
        "the first Ctrl movement must turn in place before later translation"
    );
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 1);
}

/// The frame reports one final modifier state; only raw event order records a
/// mid-frame Ctrl change.
#[test]
fn modifier_changes_keep_raw_move_order_across_frames() {
    plain_then_ctrl_turn_in_one_frame();
    ctrl_turn_then_plain_move_in_one_frame();
}
