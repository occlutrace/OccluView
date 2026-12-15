//! Canonical multi-layer selection behavior.

use occluview_core::test_support::{simple_triangle_mesh, two_triangle_mesh};
use occluview_core::{Scene, SceneMesh, SceneMeshId};

use crate::app::app_layer_edits::apply_visible_selected_face_mesh_edit_action_with_limit;
use crate::layer_actions::LayerContextAction;

use super::test_fixtures::{ortho_camera, pick_hit, viewport_rect};
use super::*;

fn full_viewport_request(polygon_px: &[egui::Pos2]) -> ScreenPolygonSelectionRequest<'_> {
    ScreenPolygonSelectionRequest {
        viewport_rect: viewport_rect(),
        polygon_px,
        unmark: false,
        through_mesh: true,
    }
}

#[test]
fn hidden_selection_is_retained_but_visible_plan_excludes_it() {
    let Some(mesh) = simple_triangle_mesh(Some("hidden")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(mesh));
    let id = scene.meshes()[index].id();
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.select_face_hit(&scene, pick_hit(index, id, 0)));
    assert_eq!(controller.total_selected_face_count(), 1);
    assert_eq!(controller.total_selected_layer_count(), 1);

    scene.meshes_mut()[index].visible = false;
    controller.sync_to_scene(&scene);
    assert_eq!(controller.visible_selected_face_count(&scene), 0);
    assert_eq!(controller.visible_selected_layer_count(&scene), 0);
    assert!(controller.visible_selection_plan(&scene).is_empty());

    scene.meshes_mut()[index].visible = true;
    controller.sync_to_scene(&scene);
    let plan = controller.visible_selection_plan(&scene);
    assert_eq!(plan.len(), 1);
    assert_eq!(plan[0].layer_id, id);
    assert_eq!(plan[0].selection.selected_count(), 1);
}

#[test]
fn lasso_accumulates_selection_across_two_visible_layers() {
    let Some(mesh_a) = simple_triangle_mesh(Some("A")) else {
        panic!("required test setup or expected result was missing");
    };
    let Some(mesh_b) = simple_triangle_mesh(Some("B")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh_a));
    scene.add(SceneMesh::new(mesh_b));
    let polygon = [
        egui::pos2(0.0, 0.0),
        egui::pos2(400.0, 0.0),
        egui::pos2(400.0, 400.0),
        egui::pos2(0.0, 400.0),
    ];
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.select_faces_in_screen_polygon(
        &scene,
        &ortho_camera(),
        full_viewport_request(&polygon),
    ));

    let plan = controller.visible_selection_plan(&scene);
    assert_eq!(plan.len(), 2);
    assert_eq!(controller.total_selected_face_count(), 2);
    assert_eq!(controller.total_selected_layer_count(), 2);
}

#[test]
fn face_clicks_accumulate_by_hit_layer_without_switching_state() {
    let Some(mesh_a) = two_triangle_mesh(Some("A")) else {
        panic!("required test setup or expected result was missing");
    };
    let Some(mesh_b) = two_triangle_mesh(Some("B")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let index_a = scene.add(SceneMesh::new(mesh_a));
    let index_b = scene.add(SceneMesh::new(mesh_b));
    let id_a = scene.meshes()[index_a].id();
    let id_b = scene.meshes()[index_b].id();
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.select_face_hit(&scene, pick_hit(index_a, id_a, 0)));
    assert!(controller.select_face_hit(&scene, pick_hit(index_b, id_b, 1)));

    let plan = controller.visible_selection_plan(&scene);
    assert_eq!(plan.len(), 2);
    assert_eq!(controller.total_selected_face_count(), 2);
    assert_eq!(controller.total_selected_layer_count(), 2);
    assert!(plan.iter().any(|entry| entry.layer_id == id_a));
    assert!(plan.iter().any(|entry| entry.layer_id == id_b));
}

#[test]
fn object_picks_accumulate_components_across_two_visible_layers() {
    let Some(mesh_a) = two_triangle_mesh(Some("A")) else {
        panic!("required test setup or expected result was missing");
    };
    let Some(mesh_b) = two_triangle_mesh(Some("B")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let index_a = scene.add(SceneMesh::new(mesh_a));
    let index_b = scene.add(SceneMesh::new(mesh_b));
    let id_a = scene.meshes()[index_a].id();
    let id_b = scene.meshes()[index_b].id();
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.select_component_hit(&scene, pick_hit(index_a, id_a, 0), false));
    assert!(controller.select_component_hit(&scene, pick_hit(index_b, id_b, 1), false));

    let plan = controller.visible_selection_plan(&scene);
    assert_eq!(plan.len(), 2);
    assert_eq!(plan[0].layer_id, id_a);
    assert_eq!(plan[0].selection.selected_count(), 1);
    assert_eq!(plan[1].layer_id, id_b);
    assert_eq!(plan[1].selection.selected_count(), 1);
}

#[test]
fn topology_sync_invalidates_only_the_affected_layer() {
    let Some(mesh_a) = two_triangle_mesh(Some("A")) else {
        panic!("required test setup or expected result was missing");
    };
    let Some(mesh_b) = two_triangle_mesh(Some("B")) else {
        panic!("required test setup or expected result was missing");
    };
    let Some(rebuilt_a) = simple_triangle_mesh(Some("A-rebuilt")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let index_a = scene.add(SceneMesh::new(mesh_a));
    let index_b = scene.add(SceneMesh::new(mesh_b));
    let id_a = scene.meshes()[index_a].id();
    let id_b = scene.meshes()[index_b].id();
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.select_face_hit(&scene, pick_hit(index_a, id_a, 0)));
    assert!(controller.select_face_hit(&scene, pick_hit(index_b, id_b, 1)));
    scene.meshes_mut()[index_a].mesh = std::sync::Arc::new(rebuilt_a);
    controller.sync_to_scene(&scene);

    let plan = controller.visible_selection_plan(&scene);
    assert_eq!(plan.len(), 1);
    assert_eq!(plan[0].layer_id, id_b);
    assert_eq!(controller.total_selected_face_count(), 1);
}

#[test]
fn visible_bulk_operations_ignore_hidden_layers() {
    let Some(mesh_a) = two_triangle_mesh(Some("A")) else {
        panic!("required test setup or expected result was missing");
    };
    let Some(mesh_b) = two_triangle_mesh(Some("B")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh_a));
    let index_b = scene.add(SceneMesh::new(mesh_b));
    scene.meshes_mut()[index_b].visible = false;
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.select_all_visible_selections(&scene));
    assert_eq!(controller.visible_selected_face_count(&scene), 2);
    assert_eq!(controller.visible_selected_layer_count(&scene), 1);
    assert_eq!(controller.visible_selections(&scene).count(), 1);
    assert!(controller.invert_visible_selections(&scene));
    assert_eq!(controller.visible_selected_face_count(&scene), 0);
    assert!(!controller.clear_visible_selections(&scene));
}

/// A layer-menu action targets every marked visible layer via the Mesh Editor selection plan.
#[test]
fn a_menu_action_targets_every_marked_visible_layer() {
    let Some(mesh_a) = two_triangle_mesh(Some("A")) else {
        panic!("required test setup or expected result was missing");
    };
    let Some(mesh_b) = two_triangle_mesh(Some("B")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let index_a = scene.add(SceneMesh::new(mesh_a));
    let index_b = scene.add(SceneMesh::new(mesh_b));
    let id_a = scene.meshes()[index_a].id();
    let id_b = scene.meshes()[index_b].id();
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.select_face_hit(&scene, pick_hit(index_a, id_a, 0)));
    assert!(controller.select_face_hit(&scene, pick_hit(index_b, id_b, 1)));

    let targets: Vec<SceneMeshId> = controller
        .visible_selection_plan(&scene)
        .into_iter()
        .map(|selection| selection.layer_id)
        .collect();
    assert_eq!(
        targets.len(),
        2,
        "a menu action must carry both marked layers, not just the clicked one"
    );
    assert!(targets.contains(&id_a) && targets.contains(&id_b));

    let Ok(apply) = apply_visible_selected_face_mesh_edit_action_with_limit(
        &mut scene,
        &mut controller,
        LayerContextAction::DeleteSelectedFaces,
        None,
    ) else {
        unreachable!("deleting one marked face per layer must succeed");
    };
    assert!(apply.apply.scene_changed, "the scene must change");
    for entry in scene.meshes() {
        assert_eq!(
            entry.mesh.triangle_count(),
            1,
            "each layer keeps the one triangle that was not marked"
        );
    }
}

#[test]
fn lasso_skips_hidden_layers() {
    let Some(mesh_a) = simple_triangle_mesh(Some("A")) else {
        panic!("required test setup or expected result was missing");
    };
    let Some(mesh_b) = simple_triangle_mesh(Some("B")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let index_a = scene.add(SceneMesh::new(mesh_a));
    let index_b = scene.add(SceneMesh::new(mesh_b));
    let id_a = scene.meshes()[index_a].id();
    scene.meshes_mut()[index_b].visible = false;
    let polygon = [
        egui::pos2(0.0, 0.0),
        egui::pos2(400.0, 0.0),
        egui::pos2(400.0, 400.0),
        egui::pos2(0.0, 400.0),
    ];
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.select_faces_in_screen_polygon(
        &scene,
        &ortho_camera(),
        full_viewport_request(&polygon),
    ));

    assert_eq!(controller.total_selected_face_count(), 1);
    assert_eq!(controller.total_selected_layer_count(), 1);
    let plan = controller.visible_selection_plan(&scene);
    assert_eq!(plan.len(), 1);
    assert_eq!(plan[0].layer_id, id_a);
}
