//! Toolbar shortcut and button-state tests.

use std::sync::Arc;

use anyhow::Context as _;
use eframe::egui;
use occluview_core::{Mesh, Scene, SceneMesh};

use crate::app::OccluViewApp;
use crate::app::app_test_support::{key_event, named_scene};
use crate::edit_mode::EditModeCommand;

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
        let mut app = OccluViewApp::new_for_tests(ctx.clone());
        ctx.run_ui(
            egui::RawInput {
                events: vec![key_event(key)],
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
        let mut app = OccluViewApp::new_for_tests(ctx.clone());
        let model = Arc::new(named_scene("surface", 0.0));
        app.workspace.scenes[0].document.scene = Some(model.clone());
        assert!(
            app.workspace.scenes[0]
                .document
                .edit_mode
                .begin_face_selection(&model.meshes()[0], &model)
        );
        if busy {
            assert!(
                app.workspace.scenes[0]
                    .document
                    .edit_mode
                    .begin_scene_edit(&model, model.meshes()[0].id(), EditModeCommand::MoveLayer,)
                    .is_some()
            );
        }
        ctx.run_ui(
            egui::RawInput {
                events: vec![key_event(key)],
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
    let mut app = OccluViewApp::new_for_tests(ctx.clone());
    let mut model = named_scene("surface", 0.0);
    model.meshes_mut()[0].visible = false;
    app.workspace.scenes[0].document.scene = Some(Arc::new(model));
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

#[test]
fn empty_triangle_layers_do_not_enable_the_edit_toolbar_button() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = OccluViewApp::new_for_tests(ctx.clone());
    let mut model = Scene::new();
    model.add(SceneMesh::new(Arc::new(Mesh::empty())));
    app.workspace.scenes[0].document.scene = Some(Arc::new(model));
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
    assert!(
        edit.is_disabled(),
        "Edit needs a visible triangle mesh with faces"
    );
    Ok(())
}

#[test]
fn edit_entry_skips_an_empty_leading_layer_and_opens_a_drawable_one() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let mut app = OccluViewApp::new_for_tests(ctx.clone());
    let mut model = named_scene("surface", 0.0);
    let drawable_id = model.meshes()[0].id();
    model.insert(0, SceneMesh::new(Arc::new(Mesh::empty())));
    app.workspace.scenes[0].document.scene = Some(Arc::new(model));

    ctx.run_ui(
        egui::RawInput {
            events: vec![key_event(egui::Key::E)],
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
    assert!(scene.document.edit_mode.has_active_session());
    assert_eq!(
        scene.document.edit_mode.selected_layer_id(),
        Some(drawable_id),
        "the edit session must target the drawable layer"
    );
    Ok(())
}
