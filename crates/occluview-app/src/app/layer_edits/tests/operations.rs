//! Layer edit operation tests: face edits, undo and redo, and context action routing.

use std::sync::Arc;

use eframe::egui;
use glam::{Affine3A, Vec3};

use occluview_core::{CoreError, Mesh, OverlayKind, Scene, SceneMesh, ScenePickHit};
use occluview_mesh_edit::FaceSelection;

use crate::app::OccluViewApp;
use crate::edit_mode::{BusyFinish, EditModeCommand, EditModeController};
use crate::layer_actions::{LayerContextAction, LayerContextRequest, next_layer_tint};

use super::super::selection_ops::run_face_edit;
use super::super::undo_redo::apply_layer_undo;
use super::super::whole_mesh::apply_layer_mesh_edit;
use super::super::{
    apply_layer_context_action_with_status, apply_visible_selected_face_mesh_edit_action_for_test,
};
use super::{
    assert_same_color, clean_tetrahedron, request, scene_with_islands, scene_with_two_triangles,
    vertex,
};

fn select_face_at(
    scene: &Scene,
    edit_mode: &mut EditModeController,
    triangle_index: usize,
    point: Vec3,
) {
    let layer_id = scene.meshes()[0].id();
    assert!(edit_mode.select_face_hit(
        scene,
        ScenePickHit {
            layer_index: 0,
            layer_id,
            triangle_index,
            point,
            distance: 10.0,
        },
    ));
}

#[test]
fn mesh_edit_layer_action_replaces_geometry_and_preserves_layer_material() {
    let Some(mut scene) = scene_with_islands() else {
        panic!("required test setup or expected result was missing");
    };
    let before_transform = scene.meshes()[0].transform;
    let before_tint = scene.meshes()[0].tint;
    let before_opacity = scene.meshes()[0].opacity;
    let before_wireframe = scene.meshes()[0].wireframe;
    let before_indices = scene.meshes()[0].mesh.indices().to_vec();

    let action = request(&scene, 0, LayerContextAction::InvertNormals);
    let apply = apply_layer_mesh_edit(&mut scene, action, None);
    assert!(apply.is_ok(), "invert-normals action should succeed");
    let Ok((apply, _report)) = apply else {
        panic!("required test setup or expected result was missing");
    };

    assert!(apply.scene_changed);
    assert!(apply.structural_scene_change);
    assert_ne!(scene.meshes()[0].mesh.indices(), before_indices.as_slice());
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 3);
    assert_eq!(scene.meshes()[0].transform, before_transform);
    assert_same_color(scene.meshes()[0].tint, before_tint);
    assert_eq!(
        scene.meshes()[0].opacity.to_bits(),
        before_opacity.to_bits()
    );
    assert_eq!(scene.meshes()[0].wireframe, before_wireframe);
}

#[test]
fn mesh_edit_layer_action_drops_vertex_indexed_overlay() {
    let Some(mut scene) = scene_with_islands() else {
        panic!("required test setup or expected result was missing");
    };
    let vertex_count = scene.meshes()[0].mesh.vertices().len();
    let colors = Arc::new(vec![[1u8, 2, 3, 255]; vertex_count]);
    scene.meshes_mut()[0] = scene.meshes()[0]
        .clone()
        .with_overlay(OverlayKind::Paint, Some(colors));
    let action = request(&scene, 0, LayerContextAction::InvertNormals);
    let apply = apply_layer_mesh_edit(&mut scene, action, None);
    assert!(apply.is_ok(), "invert-normals action should succeed");
    let Ok((apply, _report)) = apply else {
        panic!("required test setup or expected result was missing");
    };

    assert!(apply.scene_changed);
    assert_eq!(
        scene.meshes()[0].overlay_kind(),
        None,
        "replacing the mesh must drop its vertex-indexed overlay"
    );
}

#[test]
fn mesh_edit_layer_action_rejects_point_cloud_without_mutating_scene() {
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(Mesh::point_cloud(
        Some("cloud".into()),
        vec![vertex(0.0, 0.0, 0.0)],
    )));

    let action = request(&scene, 0, LayerContextAction::InvertNormals);
    let err = apply_layer_mesh_edit(&mut scene, action, None);
    assert!(err.is_err(), "point cloud edit should be rejected");
    let Err(err) = err else {
        panic!("required test setup or expected result was missing");
    };

    assert!(err.to_string().contains("point cloud"));
    assert!(scene.meshes()[0].mesh.is_point_cloud());
}

#[test]
fn mesh_edit_layer_action_ignores_stale_layer_identity_without_mutating_scene() {
    let Some(mut scene) = scene_with_islands() else {
        panic!("required test setup or expected result was missing");
    };
    let stale_layer_id = SceneMesh::new(Mesh::empty()).id();
    let before_indices = scene.meshes()[0].mesh.indices().to_vec();

    let apply = apply_layer_mesh_edit(
        &mut scene,
        LayerContextRequest {
            index: 0,
            layer_id: stale_layer_id,
            action: LayerContextAction::InvertNormals,
        },
        None,
    );

    assert!(apply.is_ok());
    let Ok((apply, _report)) = apply else {
        panic!("required test setup or expected result was missing");
    };
    assert!(!apply.scene_changed);
    assert_eq!(scene.meshes()[0].mesh.indices(), before_indices.as_slice());
}

#[test]
fn undo_leaves_the_restored_layer_with_a_cached_bounding_box() {
    let Some(mut scene) = scene_with_islands() else {
        panic!("required test setup or expected result was missing");
    };

    // Start cold so the snapshot the history keeps is the uncached one.
    let vertices = scene.meshes()[0].mesh.vertices().to_vec();
    let Some(cold) = scene.meshes()[0]
        .mesh
        .with_sculpted_vertices_uncached(vertices)
    else {
        panic!("required test setup or expected result was missing");
    };
    assert!(!cold.bbox_is_cached(), "the fixture should start cold");
    scene.meshes_mut()[0].mesh = Arc::new(cold);

    let request = request(&scene, 0, LayerContextAction::InvertNormals);
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    let Some(token) =
        edit_mode.begin_layer_edit(&scene.meshes()[0], EditModeCommand::InvertNormals)
    else {
        panic!("required test setup or expected result was missing");
    };
    let apply = apply_layer_mesh_edit(&mut scene, request, None);
    assert!(apply.is_ok(), "mesh edit should succeed");
    let _ = edit_mode.finish_layer_edit_success(token);

    let apply = apply_layer_undo(
        &mut scene,
        LayerContextRequest {
            action: LayerContextAction::UndoLastMeshEdit,
            ..request
        },
        &mut edit_mode,
    );

    assert!(apply.scene_changed, "the undo should have applied");
    assert!(
        scene.meshes()[0].mesh.bbox_is_cached(),
        "the undo path must warm the box of the mesh it installs"
    );
}

#[test]
fn undo_layer_mesh_edit_restores_geometry_and_keeps_current_display_state() {
    let Some(mut scene) = scene_with_islands() else {
        panic!("required test setup or expected result was missing");
    };
    let request = request(&scene, 0, LayerContextAction::InvertNormals);
    let before_indices = scene.meshes()[0].mesh.indices().to_vec();
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    let Some(token) =
        edit_mode.begin_layer_edit(&scene.meshes()[0], EditModeCommand::InvertNormals)
    else {
        panic!("required test setup or expected result was missing");
    };

    let apply = apply_layer_mesh_edit(&mut scene, request, None);
    assert!(apply.is_ok(), "mesh edit should succeed");
    let Ok((apply, _report)) = apply else {
        panic!("required test setup or expected result was missing");
    };
    assert!(apply.scene_changed);
    assert_eq!(
        edit_mode.finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    assert_ne!(scene.meshes()[0].mesh.indices(), before_indices.as_slice());

    let current_transform = Affine3A::from_translation(Vec3::new(9.0, 8.0, 7.0));
    let current_tint = [0.9, 0.1, 0.2, 1.0];
    scene.meshes_mut()[0].transform = current_transform;
    scene.meshes_mut()[0].tint = current_tint;
    scene.meshes_mut()[0].opacity = 0.25;
    scene.meshes_mut()[0].visible = false;
    scene.meshes_mut()[0].wireframe = false;

    let apply = apply_layer_undo(
        &mut scene,
        LayerContextRequest {
            action: LayerContextAction::UndoLastMeshEdit,
            ..request
        },
        &mut edit_mode,
    );

    assert!(apply.scene_changed);
    assert!(apply.structural_scene_change);
    assert_eq!(scene.meshes()[0].mesh.indices(), before_indices.as_slice());
    assert_eq!(scene.meshes()[0].transform, current_transform);
    assert_same_color(scene.meshes()[0].tint, current_tint);
    assert_eq!(scene.meshes()[0].opacity.to_bits(), 0.25f32.to_bits());
    assert!(!scene.meshes()[0].visible);
    assert!(!scene.meshes()[0].wireframe);
}

#[test]
fn undo_layer_mesh_edit_drops_vertex_indexed_overlay() {
    let Some(mut scene) = scene_with_islands() else {
        panic!("required test setup or expected result was missing");
    };
    let request = request(&scene, 0, LayerContextAction::InvertNormals);
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    let Some(token) =
        edit_mode.begin_layer_edit(&scene.meshes()[0], EditModeCommand::InvertNormals)
    else {
        panic!("required test setup or expected result was missing");
    };
    let apply = apply_layer_mesh_edit(&mut scene, request, None);
    assert!(apply.is_ok(), "mesh edit should succeed");
    assert_eq!(
        edit_mode.finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    let vertex_count = scene.meshes()[0].mesh.vertices().len();
    let colors = Arc::new(vec![[9u8, 8, 7, 255]; vertex_count]);
    scene.meshes_mut()[0] = scene.meshes()[0]
        .clone()
        .with_overlay(OverlayKind::Paint, Some(colors));

    let apply = apply_layer_undo(
        &mut scene,
        LayerContextRequest {
            action: LayerContextAction::UndoLastMeshEdit,
            ..request
        },
        &mut edit_mode,
    );

    assert!(apply.scene_changed);
    assert_eq!(
        scene.meshes()[0].overlay_kind(),
        None,
        "restoring mesh geometry must drop its vertex-indexed overlay"
    );
}

#[test]
fn undo_layer_mesh_edit_ignores_stale_layer_identity_without_popping_history() {
    let Some(mut scene) = scene_with_islands() else {
        panic!("required test setup or expected result was missing");
    };
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    let Some(token) =
        edit_mode.begin_layer_edit(&scene.meshes()[0], EditModeCommand::InvertNormals)
    else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(
        edit_mode.finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    let stale_layer_id = SceneMesh::new(Mesh::empty()).id();
    let before_triangle_count = scene.meshes()[0].mesh.triangle_count();

    let apply = apply_layer_undo(
        &mut scene,
        LayerContextRequest {
            index: 0,
            layer_id: stale_layer_id,
            action: LayerContextAction::UndoLastMeshEdit,
        },
        &mut edit_mode,
    );

    assert!(!apply.scene_changed);
    assert_eq!(
        scene.meshes()[0].mesh.triangle_count(),
        before_triangle_count
    );
    assert_eq!(edit_mode.undo_layer_id(), Some(scene.meshes()[0].id()));
}

#[test]
fn selected_face_mesh_edit_deletes_selection_and_records_undo() {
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
        LayerContextAction::DeleteSelectedFaces,
    );

    assert!(apply.is_ok(), "delete selected faces should succeed");
    let Ok(outcome) = apply else {
        panic!("required test setup or expected result was missing");
    };
    let apply = outcome.apply;
    assert!(apply.scene_changed);
    assert!(apply.structural_scene_change);
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 1);
    assert_eq!(scene.meshes()[0].mesh.indices(), &[0, 1, 2]);
    assert_eq!(scene.meshes()[0].transform, before_transform);
    assert_same_color(scene.meshes()[0].tint, before_tint);
    assert_eq!(
        scene.meshes()[0].opacity.to_bits(),
        before_opacity.to_bits()
    );
    assert_eq!(scene.meshes()[0].wireframe, before_wireframe);
    assert_eq!(edit_mode.undo_layer_id(), Some(layer_id));
    // The op leaves the pre-op selection mask in place; the caller syncs it.
    edit_mode.sync_to_scene(&scene);
    assert_eq!(edit_mode.selected_layer_id(), None);
}

#[test]
fn selected_face_mesh_edit_refuses_whole_mesh_selection() {
    let Some(mut scene) = scene_with_two_triangles() else {
        panic!("required test setup or expected result was missing");
    };
    let mut edit_mode = EditModeController::new(4, 1_000_000);
    let layer = scene.meshes()[0].clone();
    assert!(edit_mode.begin_face_selection(&layer, &scene));
    assert!(edit_mode.select_all_faces());

    for action in [
        LayerContextAction::DeleteSelectedFaces,
        LayerContextAction::CropToSelectedFaces,
        LayerContextAction::CutSelectionToNewLayer,
        LayerContextAction::SeparateSelectedComponents,
    ] {
        let apply = apply_visible_selected_face_mesh_edit_action_for_test(
            &mut scene,
            &mut edit_mode,
            action,
        );
        assert!(apply.is_ok(), "whole-mesh refusal must not error");
        let Ok(outcome) = apply else {
            panic!("required test setup or expected result was missing");
        };
        let apply = outcome.apply;
        assert!(!apply.scene_changed);
        assert_eq!(scene.meshes().len(), 1);
        assert_eq!(scene.meshes()[0].mesh.triangle_count(), 2);
        assert_eq!(edit_mode.undo_layer_id(), None);
        assert!(!edit_mode.is_dirty());
    }
}

#[test]
fn whole_mesh_layer_noop_discards_snapshot_and_stays_clean() {
    let Some(mesh) = clean_tetrahedron() else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    let layer = scene.meshes()[0].clone();
    let mut edit_mode = EditModeController::new(4, 1_000_000);

    let request = request(&scene, 0, LayerContextAction::CloseHoles);
    let Some(token) = edit_mode.begin_layer_edit(&layer, EditModeCommand::CloseHoles) else {
        panic!("required test setup or expected result was missing");
    };
    let selection = FaceSelection::new(vec![true; scene.meshes()[0].mesh.triangle_count()]);
    let apply = apply_layer_mesh_edit(&mut scene, request, Some(&selection));
    assert!(
        apply.is_ok(),
        "closing holes on a watertight mesh must not error"
    );
    let Ok((apply, report)) = apply else {
        panic!("required test setup or expected result was missing");
    };
    assert!(report.is_some(), "a content no-op still returns the report");

    assert!(!apply.scene_changed);
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 4);
    let _ = edit_mode.finish_edit_noop(token);
    assert_eq!(edit_mode.undo_layer_id(), None);
    assert!(!edit_mode.is_dirty());
}

#[test]
fn selected_face_mesh_edit_crops_to_selection_and_ignores_stale_layer() {
    let Some(mut scene) = scene_with_two_triangles() else {
        panic!("required test setup or expected result was missing");
    };
    let layer_id = scene.meshes()[0].id();
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let Some(mut context) = app.active_context() else {
        panic!("active scene");
    };
    context.document.scene = Some(Arc::new(scene.clone()));
    select_face_at(
        &scene,
        &mut context.document.edit_mode,
        1,
        Vec3::new(2.25, 0.25, 0.0),
    );

    let stale_layer_id = SceneMesh::new(Mesh::empty()).id();
    let stale = apply_layer_context_action_with_status(
        &mut context,
        &mut scene,
        &[],
        LayerContextRequest {
            index: 0,
            layer_id: stale_layer_id,
            action: LayerContextAction::CropToSelectedFaces,
        },
    );
    assert!(!stale.scene_changed);
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 2);
    assert_eq!(
        context.document.edit_mode.selected_layer_id(),
        Some(layer_id)
    );

    let request = request(&scene, 0, LayerContextAction::CropToSelectedFaces);
    let apply = apply_layer_context_action_with_status(&mut context, &mut scene, &[], request);

    assert!(apply.scene_changed);
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 1);
    assert_eq!(scene.meshes()[0].mesh.indices(), &[0, 1, 2]);
    assert_eq!(context.document.edit_mode.undo_layer_id(), Some(layer_id));
    context.document.edit_mode.sync_to_scene(&scene);
    assert_eq!(context.document.edit_mode.selected_layer_id(), None);
}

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
