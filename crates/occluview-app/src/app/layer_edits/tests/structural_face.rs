//! Structural face-edit tests: cut, separate, undo refusal and error routing.

use glam::Vec3;

use occluview_core::{CoreError, Mesh, SceneMesh, ScenePickHit};
use occluview_mesh_edit::FaceSelection;

use crate::edit_mode::EditModeController;
use crate::layer_actions::{LayerContextAction, LayerContextRequest, next_layer_tint};

use super::super::apply_visible_selected_face_mesh_edit_action_for_test;
use super::super::selection_ops::run_face_edit;
use super::super::undo_redo::apply_layer_undo;
use super::operations::select_face_at;
use super::{assert_same_color, scene_with_islands, scene_with_two_triangles, vertex};

#[test]
fn selected_face_mesh_cut_creates_new_layer_and_scene_undo_restores_structure() {
    let Some(mut scene) = scene_with_two_triangles() else {
        panic!("required test setup or expected result was missing");
    };
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    let layer_id = scene.meshes()[0].id();
    select_face_at(&scene, &mut edit_mode, 1, Vec3::new(2.25, 0.25, 0.0));

    let before_transform = scene.meshes()[0].transform;
    let before_tint = scene.meshes()[0].tint;
    let before_opacity = scene.meshes()[0].opacity;
    let before_wireframe = scene.meshes()[0].wireframe;

    let apply = apply_visible_selected_face_mesh_edit_action_for_test(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::CutSelectionToNewLayer,
    );

    assert!(apply.is_ok(), "cut selected faces should succeed");
    let Ok(outcome) = apply else {
        panic!("required test setup or expected result was missing");
    };
    let apply = outcome.apply;
    assert!(apply.scene_changed);
    assert!(apply.structural_scene_change);
    assert_eq!(scene.meshes().len(), 2);
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 1);
    assert_eq!(scene.meshes()[1].mesh.triangle_count(), 1);
    assert_eq!(scene.meshes()[0].transform, before_transform);
    assert_eq!(scene.meshes()[1].transform, before_transform);
    assert_same_color(scene.meshes()[0].tint, before_tint);
    // A coincident part in the source tint is invisible, so it steps the palette.
    assert_same_color(scene.meshes()[1].tint, next_layer_tint(before_tint));
    assert_eq!(
        scene.meshes()[1].opacity.to_bits(),
        before_opacity.to_bits()
    );
    assert_eq!(scene.meshes()[1].wireframe, before_wireframe);
    assert_eq!(edit_mode.undo_layer_id(), Some(layer_id));
    edit_mode.sync_to_scene(&scene);
    assert_eq!(edit_mode.selected_layer_id(), None);

    let undo = apply_layer_undo(
        &mut scene,
        LayerContextRequest {
            index: 0,
            layer_id,
            action: LayerContextAction::UndoLastMeshEdit,
        },
        &mut edit_mode,
    );

    assert!(undo.scene_changed);
    assert!(undo.structural_scene_change);
    assert_eq!(scene.meshes().len(), 1);
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 2);
    assert_eq!(scene.meshes()[0].id(), layer_id);
}

#[test]
fn structural_undo_is_refused_when_a_layer_is_appended_after_the_cut() {
    let Some(mut scene) = scene_with_two_triangles() else {
        panic!("required test setup or expected result was missing");
    };
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    let layer_id = scene.meshes()[0].id();
    select_face_at(&scene, &mut edit_mode, 1, Vec3::new(2.25, 0.25, 0.0));

    let apply = apply_visible_selected_face_mesh_edit_action_for_test(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::CutSelectionToNewLayer,
    );
    assert!(apply.is_ok(), "cut should succeed");
    let Ok(outcome) = apply else {
        panic!("required test setup or expected result was missing");
    };
    let apply = outcome.apply;
    assert!(apply.structural_scene_change);
    assert_eq!(scene.meshes().len(), 2);
    edit_mode.sync_to_scene(&scene);

    let appended = Mesh::new(
        Some("appended".into()),
        vec![
            vertex(9.0, 0.0, 0.0),
            vertex(10.0, 0.0, 0.0),
            vertex(9.0, 1.0, 0.0),
        ],
        vec![0, 1, 2],
    );
    assert!(appended.is_ok(), "appended mesh should build");
    let Ok(appended) = appended else {
        panic!("required test setup or expected result was missing");
    };
    scene.add(SceneMesh::new(appended));
    edit_mode.sync_to_scene(&scene);
    let appended_id = scene.meshes()[2].id();

    let undo = apply_layer_undo(
        &mut scene,
        LayerContextRequest {
            index: 0,
            layer_id,
            action: LayerContextAction::UndoLastMeshEdit,
        },
        &mut edit_mode,
    );

    // The snapshot stays on the stack, so the appended layer is not dropped.
    assert!(!undo.scene_changed);
    assert_eq!(scene.meshes().len(), 3);
    assert_eq!(scene.meshes()[2].id(), appended_id);
    assert_eq!(edit_mode.undo_layer_id(), Some(layer_id));
}

#[test]
fn selected_face_mesh_separate_splits_components_into_multiple_layers_and_undo_restores() {
    let Some(mut scene) = scene_with_islands() else {
        panic!("required test setup or expected result was missing");
    };
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    let layer_id = scene.meshes()[0].id();
    select_face_at(&scene, &mut edit_mode, 0, Vec3::new(0.25, 0.25, 0.0));
    // A plain click adds to the highlight instead of replacing it.
    assert!(edit_mode.select_face_hit_with_mode(
        &scene,
        ScenePickHit {
            layer_index: 0,
            layer_id,
            triangle_index: 2,
            point: Vec3::new(4.25, 0.25, 0.0),
            distance: 10.0,
        },
        false,
    ));

    let before_transform = scene.meshes()[0].transform;
    let before_tint = scene.meshes()[0].tint;

    let apply = apply_visible_selected_face_mesh_edit_action_for_test(
        &mut scene,
        &mut edit_mode,
        LayerContextAction::SeparateSelectedComponents,
    );

    assert!(apply.is_ok(), "separate selected components should succeed");
    let Ok(outcome) = apply else {
        panic!("required test setup or expected result was missing");
    };
    let apply = outcome.apply;
    assert!(apply.scene_changed);
    assert!(apply.structural_scene_change);
    assert_eq!(scene.meshes().len(), 3);
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 1);
    assert_eq!(scene.meshes()[1].mesh.triangle_count(), 1);
    assert_eq!(scene.meshes()[2].mesh.triangle_count(), 1);
    assert_eq!(scene.meshes()[1].transform, before_transform);
    assert_eq!(scene.meshes()[2].transform, before_transform);
    // Spawned parts step the palette so the divide is visible on screen.
    let first_part_tint = next_layer_tint(before_tint);
    assert_same_color(scene.meshes()[1].tint, first_part_tint);
    assert_same_color(scene.meshes()[2].tint, next_layer_tint(first_part_tint));
    assert_eq!(edit_mode.undo_layer_id(), Some(layer_id));
    edit_mode.sync_to_scene(&scene);
    assert_eq!(edit_mode.selected_layer_id(), None);

    let undo = apply_layer_undo(
        &mut scene,
        LayerContextRequest {
            index: 0,
            layer_id,
            action: LayerContextAction::UndoLastMeshEdit,
        },
        &mut edit_mode,
    );

    assert!(undo.scene_changed);
    assert!(undo.structural_scene_change);
    assert_eq!(scene.meshes().len(), 1);
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 3);
    assert_eq!(scene.meshes()[0].id(), layer_id);
}

#[test]
fn non_face_edit_action_errors_instead_of_aborting() {
    let Ok(mesh) = Mesh::new(
        Some("m".into()),
        vec![
            vertex(0.0, 0.0, 0.0),
            vertex(1.0, 0.0, 0.0),
            vertex(0.0, 1.0, 0.0),
        ],
        vec![0, 1, 2],
    ) else {
        panic!("required test setup or expected result was missing");
    };
    let selection = FaceSelection::new(vec![true]);

    let result = run_face_edit(&mesh, &selection, LayerContextAction::NextTint);
    assert!(
        matches!(result, Err(CoreError::Geometry(_))),
        "non-face-edit action should return an error, got {result:?}"
    );
}
