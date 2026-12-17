use super::*;

#[test]
fn ctrl_a_reports_a_selection_that_spans_layers() {
    let ctx = egui::Context::default();
    let (mut app, _) = scene_with_marked_faces(&ctx);
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };
    let Some(scene) = context.document.scene.clone() else {
        panic!("scene");
    };
    assert!(context.document.edit_mode.clear_visible_selections(&scene));
    drop(scene);

    let raw = egui::RawInput {
        events: vec![egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        }],
        ..Default::default()
    };
    ctx.run_ui(raw, |ui| {
        context.handle_edit_shortcuts_unguarded(ui.ctx());
    })
    .drop_without_applying_deltas();

    let expected = context.ui.locale.tr_plural(
        message_id!("edit-selected-faces-across"),
        &[],
        &[("faces", 4), ("layers", 2)],
    );
    assert_eq!(
        context.scene_ui.status_message.as_deref(),
        Some(expected.as_str())
    );
}

#[test]
fn ctrl_shift_z_applies_a_pending_redo() {
    let ctx = egui::Context::default();
    let (mut app, _) = scene_with_marked_faces(&ctx);
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };
    context.request_edit_session_action(LayerContextAction::DeleteSelectedFaces, &ctx);
    context.apply_history_navigation(false, &ctx);
    assert!(context.document.scene.as_ref().is_some_and(|scene| {
        scene
            .meshes()
            .iter()
            .all(|entry| entry.mesh.triangle_count() == 2)
    }));

    let raw = egui::RawInput {
        events: vec![egui::Event::Key {
            key: egui::Key::Z,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        }],
        ..Default::default()
    };
    ctx.run_ui(raw, |ui| {
        context.handle_edit_shortcuts_unguarded(ui.ctx());
    })
    .drop_without_applying_deltas();

    assert!(context.document.scene.as_ref().is_some_and(|scene| {
        scene
            .meshes()
            .iter()
            .all(|entry| entry.mesh.triangle_count() == 1)
    }));
}
