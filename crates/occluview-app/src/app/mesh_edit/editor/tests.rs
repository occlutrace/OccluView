//! Mesh editor tests: selection modes, session lifecycle, and edit action dispatch.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use glam::Vec3;
use occluview_core::{Mesh, Scene, SceneMesh, SceneMeshId, ScenePickHit, Vertex};

use crate::app::OccluViewApp;
use crate::app::layer_edits::apply_layer_context_action_with_status;
use crate::i18n::message_id;
use crate::layer_actions::LayerContextRequest;
use crate::layers_overlay::layer_label;
use crate::mesh_editor::overlay;

use super::*;

fn scene_with_marked_faces(ctx: &egui::Context) -> (OccluViewApp, BTreeSet<SceneMeshId>) {
    let Ok(mesh) = Mesh::new(
        Some("scan".into()),
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::Y),
            Vertex::at(Vec3::Z),
        ],
        vec![0, 1, 2, 0, 3, 1],
    ) else {
        panic!("valid mesh");
    };
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh.clone()));
    scene.add(SceneMesh::new(mesh));
    let original_ids = scene
        .meshes()
        .iter()
        .map(SceneMesh::id)
        .collect::<BTreeSet<_>>();
    let mut app = OccluViewApp::new_for_tests(ctx.clone());
    {
        let Some(context) = app.active_context() else {
            panic!("active scene");
        };
        context.document.scene = Some(Arc::new(scene.clone()));
        assert!(
            context
                .document
                .edit_mode
                .begin_face_selection(&scene.meshes()[0], &scene)
        );
        for (index, entry) in scene.meshes().iter().enumerate() {
            assert!(context.document.edit_mode.select_face_hit(
                &scene,
                ScenePickHit {
                    layer_index: index,
                    layer_id: entry.id(),
                    triangle_index: 0,
                    point: Vec3::ZERO,
                    distance: 1.0,
                },
            ));
        }
    }
    (app, original_ids)
}

#[test]
fn mesh_editor_session_actions_apply_and_restore_every_layer() {
    for action in [
        LayerContextAction::DeleteSelectedFaces,
        LayerContextAction::CropToSelectedFaces,
        LayerContextAction::CutSelectionToNewLayer,
        LayerContextAction::SeparateSelectedComponents,
    ] {
        let ctx = egui::Context::default();
        let (mut app, original_ids) = scene_with_marked_faces(&ctx);
        let Some(mut context) = app.active_context() else {
            panic!("active scene");
        };

        context.request_edit_session_action(action, &ctx);
        let Some(edited) = context.document.scene.as_ref() else {
            panic!("edited live scene");
        };
        assert!(
            edited
                .meshes()
                .iter()
                .all(|entry| entry.mesh.triangle_count() == 1)
        );
        let expected_layers = if matches!(
            action,
            LayerContextAction::DeleteSelectedFaces | LayerContextAction::CropToSelectedFaces
        ) {
            2
        } else {
            4
        };
        assert_eq!(edited.meshes().len(), expected_layers);
        let edited_ids = edited
            .meshes()
            .iter()
            .map(SceneMesh::id)
            .collect::<BTreeSet<_>>();
        assert_eq!(context.document.unsaved_edit_layer_ids, edited_ids);
        assert_eq!(context.document.edit_mode.undo_len(), 1);

        context.document.clear_unsaved_mesh_edits();
        context.apply_history_navigation(false, &ctx);
        let Some(restored) = context.document.scene.as_ref() else {
            panic!("restored live scene");
        };
        assert_eq!(restored.meshes().len(), 2);
        assert!(
            restored
                .meshes()
                .iter()
                .all(|entry| entry.mesh.triangle_count() == 2)
        );
        assert_eq!(context.document.unsaved_edit_layer_ids, original_ids);

        context.document.clear_unsaved_mesh_edits();
        context.apply_history_navigation(true, &ctx);
        let Some(restored) = context.document.scene.as_ref() else {
            panic!("redone live scene");
        };
        assert_eq!(restored.meshes().len(), expected_layers);
        assert!(
            restored
                .meshes()
                .iter()
                .all(|entry| entry.mesh.triangle_count() == 1)
        );
        assert_eq!(context.document.unsaved_edit_layer_ids, edited_ids);
    }
}

/// Object pick marks the whole layer, and Delete removes it in one history step.
#[test]
fn deleting_a_whole_object_removes_its_layer() {
    for with_partial_mark_elsewhere in [false, true] {
        let ctx = egui::Context::default();
        let (mut app, _) = scene_with_marked_faces(&ctx);
        let Some(mut context) = app.active_context() else {
            panic!("active scene");
        };
        let Some(scene) = context.document.scene.clone() else {
            panic!("scene");
        };
        let (whole, other) = (scene.meshes()[0].id(), scene.meshes()[1].id());
        if !with_partial_mark_elsewhere {
            assert!(context.document.edit_mode.clear_visible_selections(&scene));
        }
        assert!(context.document.edit_mode.select_component_hit(
            &scene,
            ScenePickHit {
                layer_index: 0,
                layer_id: whole,
                triangle_index: 1,
                point: Vec3::ZERO,
                distance: 1.0,
            },
            false,
        ));
        drop(scene);

        context.request_edit_session_action(LayerContextAction::DeleteSelectedFaces, &ctx);
        let layers = |context: &SceneContext<'_>| {
            context.document.scene.as_ref().map(|scene| {
                scene
                    .meshes()
                    .iter()
                    .map(|entry| (entry.id(), entry.mesh.triangle_count()))
                    .collect::<Vec<_>>()
            })
        };
        let left = if with_partial_mark_elsewhere { 1 } else { 2 };
        assert_eq!(
            layers(&context),
            Some(vec![(other, left)]),
            "the whole object is gone and the other layer lost only its marked faces"
        );
        assert!(
            !context.document.unsaved_edit_layer_ids.contains(&whole),
            "a layer that left the scene has nothing left to save"
        );
        assert_eq!(context.document.edit_mode.undo_len(), 1);

        context.apply_history_navigation(false, &ctx);
        assert_eq!(layers(&context), Some(vec![(whole, 2), (other, 2)]));
        context.apply_history_navigation(true, &ctx);
        assert_eq!(layers(&context), Some(vec![(other, left)]));
    }
}

#[test]
fn whole_selection_refusal_is_visible_from_panel_and_menu() {
    for action in [
        LayerContextAction::DeleteSelectedFaces,
        LayerContextAction::CropToSelectedFaces,
        LayerContextAction::CutSelectionToNewLayer,
        LayerContextAction::SeparateSelectedComponents,
    ] {
        for from_menu in [false, true] {
            let ctx = egui::Context::default();
            let (mut app, _) = scene_with_marked_faces(&ctx);
            let Some(mut context) = app.active_context() else {
                panic!("active scene")
            };
            let Some(original) = context.document.scene.clone() else {
                panic!("scene")
            };
            assert!(
                context
                    .document
                    .edit_mode
                    .select_all_visible_selections(&original)
            );
            let labels = original
                .meshes()
                .iter()
                .enumerate()
                .map(|(index, entry)| layer_label(&[], entry, index, &context.ui.locale))
                .collect::<Vec<_>>();
            if from_menu {
                let mut draft = original.as_ref().clone();
                let request = LayerContextRequest {
                    index: 0,
                    layer_id: original.meshes()[0].id(),
                    action,
                };
                let apply =
                    apply_layer_context_action_with_status(&mut context, &mut draft, &[], request);
                assert!(!apply.scene_changed);
            } else {
                context.request_edit_session_action(action, &ctx);
            }
            let key = if action == LayerContextAction::CropToSelectedFaces {
                message_id!("select-covers-all")
            } else {
                message_id!("select-covers-remove")
            };
            assert_eq!(
                context.scene_ui.status_message.as_deref(),
                Some(
                    context
                        .ui
                        .locale
                        .tr_with(key, &[("layer", &labels[0])])
                        .as_str()
                )
            );
            assert_eq!(context.document.edit_mode.undo_len(), 0);
            assert!(context.document.unsaved_edit_layer_ids.is_empty());
            assert_eq!(
                context
                    .document
                    .scene
                    .as_ref()
                    .map(|scene| scene.meshes().len()),
                Some(2)
            );
        }
    }
}

#[test]
fn delete_shortcut_does_not_remove_faces_from_the_sculpt_tab() {
    for (tab, expected_triangles, expected_undo) in [
        (overlay::EditorTab::Sculpt, 2, 0),
        (overlay::EditorTab::EditMesh, 1, 1),
    ] {
        let ctx = egui::Context::default();
        let (mut app, _) = scene_with_marked_faces(&ctx);
        let Some(mut context) = app.active_context() else {
            panic!("active scene");
        };
        context.tools.editor_tab = tab;
        let raw = egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Delete,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        ctx.run_ui(raw, |ui| {
            context.handle_edit_shortcuts_unguarded(ui.ctx());
        })
        .drop_without_applying_deltas();

        assert_eq!(
            context.document.scene.as_ref().map(|scene| scene
                .meshes()
                .iter()
                .map(|entry| entry.mesh.triangle_count())
                .collect::<Vec<_>>()),
            Some(vec![expected_triangles, expected_triangles]),
            "{tab:?}"
        );
        assert_eq!(
            context.document.edit_mode.undo_len(),
            expected_undo,
            "{tab:?}"
        );
    }
}

#[test]
fn finish_session_keeps_the_edits_and_closes_the_session() {
    let ctx = egui::Context::default();
    let (mut app, _) = scene_with_marked_faces(&ctx);
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };

    context.request_edit_session_action(LayerContextAction::DeleteSelectedFaces, &ctx);
    context.finish_mesh_edit_session(&ctx);

    assert!(!context.document.edit_mode.has_active_session());
    let Some(scene) = context.document.scene.as_ref() else {
        panic!("edited live scene");
    };
    assert!(
        scene
            .meshes()
            .iter()
            .all(|entry| entry.mesh.triangle_count() == 1)
    );
    assert_eq!(context.document.unsaved_edit_layer_ids.len(), 2);
    assert_eq!(context.document.edit_mode.undo_len(), 1);
    let expected = context.ui.locale.tr(message_id!("session-applied"));
    assert_eq!(
        context.scene_ui.status_message.as_deref(),
        Some(expected.as_str())
    );
}

#[test]
fn empty_selection_edit_requests_a_repaint_for_the_status() {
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

    let repaint_ctx = egui::Context::default();
    context.request_edit_session_action(LayerContextAction::DeleteSelectedFaces, &repaint_ctx);

    assert_eq!(
        context.scene_ui.status_message.as_deref(),
        Some(
            context
                .ui
                .locale
                .tr(message_id!("edit-select-faces-first"))
                .as_str()
        )
    );
    assert!(
        repaint_ctx.has_requested_repaint(),
        "a status-only refusal must repaint the status line"
    );
}

#[test]
fn sculpt_busy_refuses_an_edit_without_changing_the_scene() {
    let ctx = egui::Context::default();
    let (mut app, _) = scene_with_marked_faces(&ctx);
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };
    context.tools.sculpt.finish_requested = true;
    let repaint_ctx = egui::Context::default();

    context.request_edit_session_action(LayerContextAction::DeleteSelectedFaces, &repaint_ctx);

    let expected = context.ui.locale.tr(message_id!("sculpt-finishing"));
    assert_eq!(
        context.scene_ui.status_message.as_deref(),
        Some(expected.as_str())
    );
    assert!(
        repaint_ctx.has_requested_repaint(),
        "the busy refusal must repaint the status line"
    );
    assert!(
        context.document.scene.as_ref().is_some_and(|scene| scene
            .meshes()
            .iter()
            .all(|entry| entry.mesh.triangle_count() == 2)),
        "a refused edit must leave every marked face untouched"
    );
    assert_eq!(context.document.edit_mode.undo_len(), 0);
}

#[test]
fn history_navigation_without_a_scene_change_requests_a_repaint_for_the_status() {
    let ctx = egui::Context::default();
    let (mut app, _) = scene_with_marked_faces(&ctx);
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };
    context.request_edit_session_action(LayerContextAction::DeleteSelectedFaces, &ctx);
    context.document.scene = Some(Arc::new(Scene::new()));

    let repaint_ctx = egui::Context::default();
    context.apply_history_navigation_now(false, &repaint_ctx);

    assert!(
        repaint_ctx.has_requested_repaint(),
        "a status-only history refusal must repaint the status line"
    );
    assert_eq!(
        context.scene_ui.status_message.as_deref(),
        Some(context.ui.locale.tr(message_id!("undo-nothing")).as_str())
    );
}

#[test]
fn cancel_session_restores_the_scene_and_the_pre_session_metadata() {
    let ctx = egui::Context::default();
    let (mut app, _) = scene_with_marked_faces(&ctx);
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };

    context.document.current_paths = vec![
        PathBuf::from("/case/upper.stl"),
        PathBuf::from("/case/lower.stl"),
    ];
    context.document.capture_edit_metadata();
    context.document.current_paths = vec![
        PathBuf::from("/elsewhere/upper.stl"),
        PathBuf::from("/elsewhere/lower.stl"),
    ];

    context.request_edit_session_action(LayerContextAction::DeleteSelectedFaces, &ctx);
    let Some(scene) = context.document.scene.as_ref() else {
        panic!("edited live scene");
    };
    assert!(
        scene
            .meshes()
            .iter()
            .all(|entry| entry.mesh.triangle_count() == 1)
    );

    context.cancel_mesh_edit_session(&ctx);

    assert!(!context.document.edit_mode.has_active_session());
    let Some(scene) = context.document.scene.as_ref() else {
        panic!("restored live scene");
    };
    assert!(
        scene
            .meshes()
            .iter()
            .all(|entry| entry.mesh.triangle_count() == 2)
    );
    assert_eq!(
        context.document.current_paths,
        vec![
            PathBuf::from("/case/upper.stl"),
            PathBuf::from("/case/lower.stl")
        ]
    );
    let expected = context.ui.locale.tr(message_id!("session-reverted"));
    assert_eq!(
        context.scene_ui.status_message.as_deref(),
        Some(expected.as_str())
    );
}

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
