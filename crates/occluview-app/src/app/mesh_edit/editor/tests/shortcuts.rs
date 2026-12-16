use super::*;

#[test]
fn ctrl_shift_z_without_a_redo_step_does_not_undo() {
    let ctx = egui::Context::default();
    let (mut app, _) = scene_with_marked_faces(&ctx);
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };
    context.request_edit_session_action(LayerContextAction::DeleteSelectedFaces, &ctx);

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
    assert!(
        context
            .document
            .edit_mode
            .next_history_step(HistoryDirection::Redo)
            .is_none()
    );
}

#[test]
fn lasso_selection_gesture_requires_the_edit_mesh_tab() {
    for (tab, should_capture) in [
        (overlay::EditorTab::Sculpt, false),
        (overlay::EditorTab::EditMesh, true),
    ] {
        let ctx = egui::Context::default();
        let (mut app, _) = scene_with_marked_faces(&ctx);
        let Some(mut context) = app.active_context() else {
            panic!("active scene");
        };
        context.tools.editor_tab = tab;
        if tab == overlay::EditorTab::Sculpt {
            context.tools.sculpt.armed = None;
        }
        assert!(context.document.edit_mode.lasso_armed());
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
        let point = viewport.center();
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                events: vec![egui::Event::PointerMoved(point)],
                ..Default::default()
            },
            |ui| {
                let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
                assert!(!context.track_mesh_selection_drag(ui.ctx(), &response, viewport, false));
            },
        )
        .drop_without_applying_deltas();

        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                events: vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ui| {
                let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
                assert_eq!(
                    context.track_mesh_selection_drag(ui.ctx(), &response, viewport, false),
                    should_capture,
                    "{tab:?}"
                );
            },
        )
        .drop_without_applying_deltas();

        assert_eq!(
            context.document.mesh_selection_drag.is_some(),
            should_capture,
            "{tab:?}"
        );
    }
}
