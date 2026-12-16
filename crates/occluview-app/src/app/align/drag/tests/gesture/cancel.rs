use super::*;

#[test]
fn cancel_discards_an_open_ctrl_drag_and_records_only_the_restore() {
    let DragFixture {
        mut app,
        layer,
        ctx,
        viewport: rect,
        press_at,
        modifiers,
        viewport_id,
        ..
    } = drag_fixture("cancel-open-ctrl-drag");
    app.active_context()
        .expect("live test scene")
        .arm_align_tool(&ctx);
    app.workspace.scenes[0].tools.align.tab = AlignTab::Manually;
    drive_frame(&mut app, &ctx, rect, viewport_id, vec![]);
    let moved_at = press_at + egui::vec2(50.0, -16.0);
    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::PointerMoved(press_at),
            pointer_button(press_at, true, modifiers),
            egui::Event::PointerMoved(moved_at),
        ],
    ));
    assert!(app.workspace.scenes[0].tools.align.drag.is_some());
    let moved_pose = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()
        .iter()
        .find(|entry| entry.id() == layer)
        .expect("jaw")
        .transform;
    assert_ne!(moved_pose, Affine3A::IDENTITY);
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 0);

    app.active_context()
        .expect("live test scene")
        .cancel_align_session(&ctx);
    assert!(app.workspace.scenes[0].tools.align.drag.is_none());
    assert_eq!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()[0]
            .transform,
        Affine3A::IDENTITY
    );
    assert_eq!(
        app.workspace.scenes[0].document.edit_mode.undo_len(),
        1,
        "Cancel should have one restore entry, with no drag commit before it"
    );

    app.active_context()
        .expect("live test scene")
        .apply_history_navigation_now(false, &ctx);
    assert_eq!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()
            .iter()
            .find(|entry| entry.id() == layer)
            .expect("jaw")
            .transform,
        moved_pose,
        "one undo should cancel the Cancel"
    );
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 0);
}

#[test]
fn a_command_drag_turns_the_scan_about_its_centre() {
    let DragFixture {
        mut app,
        layer,
        ctx,
        viewport: rect,
        press_at,
        viewport_id,
        target,
        ..
    } = drag_fixture("command-drag-gesture");
    let command = egui::Modifiers {
        command: true,
        ..Default::default()
    };
    let start = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()
        .iter()
        .find(|entry| entry.id() == layer)
        .expect("jaw")
        .transform;
    drive_frame(&mut app, &ctx, rect, viewport_id, vec![]);
    let moved_at = press_at + egui::vec2(60.0, 20.0);

    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::PointerMoved(press_at),
            pointer_button(press_at, true, command),
            egui::Event::PointerMoved(moved_at),
            pointer_button(moved_at, false, command),
        ],
    ));

    assert!(
        app.workspace.scenes[0].tools.align.drag.is_none(),
        "the release closes the drag"
    );
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 1);
    let entry = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()
        .iter()
        .find(|entry| entry.id() == layer)
        .expect("jaw");
    let centre = entry.mesh.bbox().center();
    let centre_before = start.transform_point3(centre);
    let centre_after = entry.transform.transform_point3(centre);
    assert!(
        (centre_after - centre_before).length() < 1e-2,
        "a command drag must turn the scan about its centre"
    );
    let target_before = start.transform_point3(target);
    let target_after = entry.transform.transform_point3(target);
    assert!(
        (target_after - target_before).length() > 0.1,
        "the grabbed surface point must turn with the scan"
    );
}
