//! Toolbar shortcut and button-state tests.

use anyhow::Context as _;

use super::*;

#[test]
fn disabled_toolbar_commands_cannot_be_armed_by_keyboard_shortcuts() -> anyhow::Result<()> {
    for key in [
        egui::Key::C,
        egui::Key::M,
        egui::Key::T,
        egui::Key::A,
        egui::Key::E,
    ] {
        let ctx = egui::Context::default();
        let mut app = crate::app::OccluViewApp::new_for_tests(ctx.clone());
        ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| {
                let Some(mut scene) = app.active_context() else {
                    panic!("scene missing");
                };
                scene.show_toolbar(ui);
            },
        )
        .drop_without_applying_deltas();
        let scene = app.active_context().context("scene missing")?;
        assert!(
            !scene.tools.cut_view.is_active(),
            "{key:?} must obey the disabled Cut button"
        );
        assert!(
            !scene.tools.measure.is_active(),
            "{key:?} must obey the disabled measurement buttons"
        );
        assert!(
            !scene.align_active(),
            "{key:?} must obey the disabled Align button"
        );
        assert!(!scene.document.edit_mode.has_active_session());
    }
    Ok(())
}

#[test]
fn toolbar_shortcuts_finish_idle_editing_except_for_cut_view() -> anyhow::Result<()> {
    for (key, busy) in [egui::Key::M, egui::Key::T, egui::Key::A, egui::Key::C]
        .into_iter()
        .flat_map(|key| [(key, false), (key, true)])
    {
        let ctx = egui::Context::default();
        let mut app = crate::app::OccluViewApp::new_for_tests(ctx.clone());
        let model = std::sync::Arc::new(super::app_test_support::named_scene("surface", 0.0));
        app.workspace.scenes[0].document.scene = Some(model.clone());
        assert!(app.workspace.scenes[0]
            .document
            .edit_mode
            .begin_face_selection(&model.meshes()[0], &model));
        if busy {
            assert!(app.workspace.scenes[0]
                .document
                .edit_mode
                .begin_scene_edit(
                    &model,
                    model.meshes()[0].id(),
                    crate::edit_mode::EditModeCommand::MoveLayer,
                )
                .is_some());
        }
        ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| {
                let Some(mut scene) = app.active_context() else {
                    panic!("scene missing");
                };
                scene.show_toolbar(ui);
            },
        )
        .drop_without_applying_deltas();
        let scene = app.active_context().context("scene missing")?;
        assert_eq!(
            scene.tools.measure.is_active(),
            !busy && matches!(key, egui::Key::M | egui::Key::T)
        );
        assert_eq!(scene.align_active(), !busy && key == egui::Key::A);
        assert!(!scene.tools.cut_view.is_active());
        assert_eq!(
            scene.document.edit_mode.has_active_session(),
            busy || key == egui::Key::C
        );
        assert_eq!(scene.document.edit_mode.is_busy(), busy);
    }
    Ok(())
}

#[test]
fn hidden_meshes_do_not_enable_the_edit_toolbar_button() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = crate::app::OccluViewApp::new_for_tests(ctx.clone());
    let mut model = super::app_test_support::named_scene("surface", 0.0);
    model.meshes_mut()[0].visible = false;
    app.workspace.scenes[0].document.scene = Some(std::sync::Arc::new(model));
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let Some(mut scene) = app.active_context() else {
            panic!("scene missing");
        };
        scene.show_toolbar(ui);
    });
    output.textures_delta.clear();
    let update = output
        .platform_output
        .accesskit_update
        .context("toolbar output")?;
    let edit = update
        .nodes
        .iter()
        .find_map(|(_, node)| (node.label() == Some("Edit")).then_some(node))
        .context("Edit button missing")?;
    assert!(edit.is_disabled(), "Edit has no visible mesh it can open");
    Ok(())
}
