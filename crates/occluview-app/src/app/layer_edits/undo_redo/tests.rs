//! Undo and redo tests: history restoration, unsaved markers, and edit state.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use glam::Vec3;

use occluview_core::test_support::two_triangle_mesh;
use occluview_core::{Mesh, SceneMesh, ScenePickHit, UnitConfidence, UnitInterpretation, Vertex};

use crate::app::OccluViewApp;
use crate::app::layer_edits::apply_layer_context_action_with_status;
use crate::edit_mode::{BusyFinish, EditModeCommand};

use super::super::selection_batch::apply_visible_selected_face_mesh_edit_action_with_limit;
use super::super::whole_mesh::apply_layer_mesh_edit;
use super::*;

#[test]
fn scene_history_marks_every_restored_mesh_unsaved() {
    for action in [
        LayerContextAction::DeleteSelectedFaces,
        LayerContextAction::CutSelectionToNewLayer,
    ] {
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
        for _ in 0..3 {
            scene.add(SceneMesh::new(mesh.clone()));
        }
        let untouched_id = scene.meshes()[2].id();
        let original_ids = scene.meshes()[..2]
            .iter()
            .map(SceneMesh::id)
            .collect::<BTreeSet<_>>();
        let mut app = OccluViewApp::new_for_tests(egui::Context::default());
        let Some(mut context) = app.active_context() else {
            panic!("active scene");
        };
        context.document.scene = Some(Arc::new(scene.clone()));
        for (index, entry) in scene.meshes().iter().take(2).enumerate() {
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
        let Ok(apply) = apply_visible_selected_face_mesh_edit_action_with_limit(
            &mut scene,
            &mut context.document.edit_mode,
            action,
            None,
        ) else {
            panic!("selection edit");
        };
        assert!(apply.apply.scene_changed);
        let edited_ids = scene
            .meshes()
            .iter()
            .map(SceneMesh::id)
            .filter(|id| *id != untouched_id)
            .collect::<BTreeSet<_>>();

        // A completed export clears dirty flags, but keeps the history.
        context.document.clear_unsaved_mesh_edits();
        assert!(apply_last_mesh_edit_undo_with_status(&mut context, &mut scene, &[]).scene_changed);
        assert_eq!(context.document.unsaved_edit_layer_ids, original_ids);

        context.document.clear_unsaved_mesh_edits();
        assert!(apply_last_mesh_edit_redo_with_status(&mut context, &mut scene, &[]).scene_changed);
        assert_eq!(context.document.unsaved_edit_layer_ids, edited_ids);
    }
}

#[test]
fn layer_edit_redo_installs_the_undone_mesh_and_marks_the_layer_unsaved() {
    let mut scene = Scene::new();
    let Some(mesh) = two_triangle_mesh(Some("invert")) else {
        panic!("a two-triangle fixture is a valid mesh");
    };
    scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[0].id();
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };
    let Some(token) = context
        .document
        .edit_mode
        .begin_layer_edit(&scene.meshes()[0], EditModeCommand::InvertNormals)
    else {
        panic!("the layer edit starts");
    };
    let request = LayerContextRequest {
        index: 0,
        layer_id,
        action: LayerContextAction::InvertNormals,
    };
    let Ok((apply, _)) = apply_layer_mesh_edit(&mut scene, request, None) else {
        panic!("inverting normals succeeds");
    };
    assert!(apply.scene_changed);
    assert_eq!(
        context.document.edit_mode.finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    let edited = scene.meshes()[0].mesh.indices().to_vec();

    assert!(apply_last_mesh_edit_undo_with_status(&mut context, &mut scene, &[]).scene_changed);
    assert_ne!(scene.meshes()[0].mesh.indices(), edited.as_slice());

    context.document.clear_unsaved_mesh_edits();
    assert!(apply_last_mesh_edit_redo_with_status(&mut context, &mut scene, &[]).scene_changed);
    assert_eq!(scene.meshes()[0].mesh.indices(), edited.as_slice());
    assert_eq!(
        context.document.unsaved_edit_layer_ids,
        BTreeSet::from([layer_id])
    );
    assert_eq!(context.document.edit_mode.redo_layer_id(), None);
    assert!(context.scene_ui.status_message.is_some());
}

#[test]
fn undoing_cut_clears_the_unsaved_marker_of_the_removed_layer() {
    let Some(mesh) = two_triangle_mesh(Some("scan")) else {
        panic!("a two-triangle fixture is a valid mesh");
    };
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    let source_id = scene.meshes()[0].id();
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };
    context.document.scene = Some(Arc::new(scene.clone()));
    assert!(context.document.edit_mode.select_face_hit(
        &scene,
        ScenePickHit {
            layer_index: 0,
            layer_id: source_id,
            triangle_index: 0,
            point: Vec3::ZERO,
            distance: 1.0,
        },
    ));
    let apply = apply_layer_context_action_with_status(
        &mut context,
        &mut scene,
        &[],
        LayerContextRequest {
            index: 0,
            layer_id: source_id,
            action: LayerContextAction::CutSelectionToNewLayer,
        },
    );
    assert!(apply.scene_changed);
    assert_eq!(scene.meshes().len(), 2);
    assert_eq!(context.document.unsaved_edit_layer_ids.len(), 2);

    assert!(apply_last_mesh_edit_undo_with_status(&mut context, &mut scene, &[]).scene_changed);
    assert_eq!(scene.meshes().len(), 1);
    assert_eq!(
        context.document.unsaved_edit_layer_ids,
        BTreeSet::from([source_id])
    );
}

#[test]
fn unit_confirmation_undo_and_redo_mark_the_changed_units_unsaved() {
    let Ok(mesh) = Mesh::new(
        Some("ambiguous scan".into()),
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::new(1.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(0.0, 1.0, 0.0)),
        ],
        vec![0, 1, 2],
    ) else {
        panic!("valid mesh");
    };
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh).with_import_units(UnitInterpretation::ambiguous_gltf()));
    let layer_id = scene.meshes()[0].id();
    let original_transform = scene.meshes()[0].transform;
    let original_vertices = scene.meshes()[0].mesh.vertices().to_vec();
    let original_size = scene.meshes()[0].mesh.bbox().size();
    let scaled_vertices: Vec<Vertex> = original_vertices
        .iter()
        .map(|vertex| Vertex {
            position: vertex.position.map(|coordinate| coordinate * 1000.0),
            ..*vertex
        })
        .collect();
    let scaled_size = original_size * 1000.0;
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };
    context.document.scene = Some(Arc::new(scene.clone()));
    let request = LayerContextRequest {
        index: 0,
        layer_id,
        action: LayerContextAction::ConfirmMeters,
    };

    assert!(
        context
            .confirm_layer_units(&mut scene, request)
            .scene_changed
    );
    assert_eq!(scene.meshes()[0].transform, original_transform);
    assert_eq!(
        scene.meshes()[0].mesh.vertices(),
        scaled_vertices.as_slice()
    );
    assert_eq!(scene.meshes()[0].mesh.bbox().size(), scaled_size);
    assert!(context.document.unsaved_edit_layer_ids.contains(&layer_id));

    context.document.clear_unsaved_mesh_edits();
    assert!(apply_last_mesh_edit_undo_with_status(&mut context, &mut scene, &[]).scene_changed);
    assert_eq!(scene.meshes()[0].transform, original_transform);
    assert_eq!(
        scene.meshes()[0].mesh.vertices(),
        original_vertices.as_slice()
    );
    assert_eq!(scene.meshes()[0].mesh.bbox().size(), original_size);
    assert_eq!(
        scene.meshes()[0].import_units().confidence,
        UnitConfidence::Ambiguous
    );
    assert!(context.document.unsaved_edit_layer_ids.contains(&layer_id));

    context.document.clear_unsaved_mesh_edits();
    assert!(apply_last_mesh_edit_redo_with_status(&mut context, &mut scene, &[]).scene_changed);
    assert_eq!(scene.meshes()[0].transform, original_transform);
    assert_eq!(
        scene.meshes()[0].mesh.vertices(),
        scaled_vertices.as_slice()
    );
    assert_eq!(scene.meshes()[0].mesh.bbox().size(), scaled_size);
    assert_eq!(
        scene.meshes()[0].import_units().confidence,
        UnitConfidence::ConfirmedByOperator
    );
    assert!(context.document.unsaved_edit_layer_ids.contains(&layer_id));
}

#[test]
fn apply_layer_undo_with_status_ignores_non_undo_requests() {
    let Some(mesh) = two_triangle_mesh(Some("scan")) else {
        panic!("a two-triangle fixture is a valid mesh");
    };
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[0].id();
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };
    context.document.scene = Some(Arc::new(scene.clone()));
    let Some(token) = context.document.edit_mode.begin_scene_edit(
        &scene,
        layer_id,
        EditModeCommand::InvertNormals,
    ) else {
        panic!("the scene edit starts");
    };
    let _ = context
        .document
        .edit_mode
        .finish_scene_edit_success(token, &scene);
    let request = LayerContextRequest {
        index: 0,
        layer_id,
        action: LayerContextAction::InvertNormals,
    };

    let apply = apply_layer_undo_with_status(&mut context, &mut scene, &[], request);

    assert!(
        !apply.scene_changed,
        "a non-undo request must not rewrite the scene"
    );
    assert_eq!(context.document.edit_mode.undo_layer_id(), Some(layer_id));
    assert!(context.scene_ui.status_message.is_none());
}

#[test]
fn undo_after_a_layer_is_added_reports_unavailable_status() {
    let Some(mesh) = two_triangle_mesh(Some("scan")) else {
        panic!("a two-triangle fixture is a valid mesh");
    };
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[0].id();
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };
    context.document.scene = Some(Arc::new(scene.clone()));
    let Some(token) = context.document.edit_mode.begin_scene_edit(
        &scene,
        layer_id,
        EditModeCommand::InvertNormals,
    ) else {
        panic!("the scene edit starts");
    };
    let _ = context
        .document
        .edit_mode
        .finish_scene_edit_success(token, &scene);
    let Some(appended) = two_triangle_mesh(Some("appended")) else {
        panic!("a two-triangle fixture is a valid mesh");
    };
    scene.add(SceneMesh::new(appended));

    let apply = apply_last_mesh_edit_undo_with_status(&mut context, &mut scene, &[]);

    assert!(!apply.scene_changed);
    assert_eq!(scene.meshes().len(), 2);
    let expected = context.ui.locale.tr_with(
        crate::i18n::message_id!("undo-unavailable"),
        &[("layer", "scan")],
    );
    assert_eq!(
        context.scene_ui.status_message.as_deref(),
        Some(expected.as_str())
    );
}

/// With an empty stack, Ctrl+Z / Ctrl+Y must report that there is nothing to do
/// rather than leaving the previous status line in place.
#[test]
fn empty_history_reports_nothing_to_undo_or_redo() {
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };
    let mut scene = Scene::new();
    let undo_expected = context
        .ui
        .locale
        .tr(crate::i18n::message_id!("undo-nothing"));
    let redo_expected = context
        .ui
        .locale
        .tr(crate::i18n::message_id!("redo-nothing"));

    context.scene_ui.status_message = Some("stale status".to_string());
    let undo = apply_last_mesh_edit_undo_with_status(&mut context, &mut scene, &[]);
    assert!(!undo.scene_changed);
    assert_eq!(
        context.scene_ui.status_message.as_deref(),
        Some(undo_expected.as_str())
    );

    context.scene_ui.status_message = Some("stale status".to_string());
    let redo = apply_last_mesh_edit_redo_with_status(&mut context, &mut scene, &[]);
    assert!(!redo.scene_changed);
    assert_eq!(
        context.scene_ui.status_message.as_deref(),
        Some(redo_expected.as_str())
    );
}

/// What the layer panel shows of a layer: visible, wireframe, colors, tint and opacity.
fn look(entry: &SceneMesh) -> (bool, bool, bool, [f32; 4], f32) {
    (
        entry.visible,
        entry.wireframe,
        entry.show_vertex_colors,
        entry.tint,
        entry.opacity,
    )
}

/// A cut from the first of two layers, committed as one scene step.
fn cut_first_layer(context: &mut SceneContext<'_>, scene: &mut Scene) {
    context.document.scene = Some(Arc::new(scene.clone()));
    let layer_id = scene.meshes()[0].id();
    assert!(context.document.edit_mode.select_face_hit(
        scene,
        ScenePickHit {
            layer_index: 0,
            layer_id,
            triangle_index: 0,
            point: Vec3::ZERO,
            distance: 1.0,
        },
    ));
    let request = LayerContextRequest {
        index: 0,
        layer_id,
        action: LayerContextAction::CutSelectionToNewLayer,
    };
    assert!(apply_layer_context_action_with_status(context, scene, &[], request).scene_changed);
    assert_eq!(scene.meshes().len(), 3);
}

#[test]
fn undo_and_redo_of_a_mesh_edit_keep_later_visibility_and_color_changes() {
    let mut scene = Scene::new();
    for name in ["upper", "lower"] {
        let Some(mesh) = two_triangle_mesh(Some(name)) else {
            panic!("a two-triangle fixture is a valid mesh");
        };
        scene.add(SceneMesh::new(mesh));
    }
    let [upper, lower] = [scene.meshes()[0].id(), scene.meshes()[1].id()];
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };
    cut_first_layer(&mut context, &mut scene);
    let Some(piece) = scene
        .meshes()
        .iter()
        .map(SceneMesh::id)
        .find(|id| ![upper, lower].contains(id))
    else {
        panic!("the cut adds a layer");
    };

    for entry in scene.meshes_mut() {
        if entry.id() == upper {
            entry.tint = [0.9, 0.1, 0.2, 1.0];
            entry.opacity = 0.35;
            entry.wireframe = true;
        } else if entry.id() == lower {
            entry.visible = false;
            entry.show_vertex_colors = false;
        } else {
            entry.opacity = 0.6;
        }
    }
    let looks = |scene: &Scene| {
        scene
            .meshes()
            .iter()
            .map(|entry| (entry.id(), look(entry)))
            .collect::<BTreeMap<_, _>>()
    };
    let mut wanted = looks(&scene);

    assert!(apply_last_mesh_edit_undo_with_status(&mut context, &mut scene, &[]).scene_changed);
    assert_eq!(
        scene.meshes()[0].mesh.triangle_count(),
        2,
        "the cut is undone"
    );
    let piece_look = wanted.remove(&piece);
    assert_eq!(looks(&scene), wanted, "undo touches the mesh, not the look");

    // A change made between undo and redo is newer than both snapshots.
    for entry in scene.meshes_mut() {
        entry.visible = entry.id() == lower;
        entry.tint = [0.3, 0.4, 0.5, 1.0];
    }
    let mut wanted = looks(&scene);
    wanted.extend(piece_look.map(|look| (piece, look)));
    assert!(apply_last_mesh_edit_redo_with_status(&mut context, &mut scene, &[]).scene_changed);
    assert_eq!(
        scene.meshes()[0].mesh.triangle_count(),
        1,
        "the cut is back"
    );
    assert_eq!(looks(&scene), wanted, "redo touches the mesh, not the look");
}
