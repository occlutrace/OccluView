//! Selection, state, and undo-history invalidation when the live scene changes.

use std::sync::Arc;

use glam::Vec3;
use occluview_core::test_support::{simple_triangle_mesh, two_triangle_mesh};
use occluview_core::{Scene, SceneMesh, ScenePickHit};

use super::super::*;

#[test]
fn controller_sync_to_scene_clears_stale_or_hidden_selection() {
    let Some(mesh) = two_triangle_mesh(Some("sync")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[layer_index].id();
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.select_face_hit(
        &scene,
        ScenePickHit {
            layer_index,
            layer_id,
            triangle_index: 0,
            point: Vec3::new(0.25, 0.25, 0.0),
            distance: 10.0,
        },
    ));
    assert_eq!(controller.selected_layer_id(), Some(layer_id));

    // Hiding the layer drops the active target; the cached marks stay.
    scene.meshes_mut()[0].visible = false;
    controller.sync_to_scene(&scene);
    assert_eq!(controller.selected_layer_id(), None);
    assert_eq!(
        controller
            .selected_faces_for_layer(layer_id)
            .map(|marks| marks.selected_count()),
        Some(1),
        "hiding the layer keeps its cached marks"
    );
}

#[test]
fn removing_the_active_layer_drops_its_selection_and_target() {
    let Some(mesh) = two_triangle_mesh(Some("removed")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[layer_index].id();
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.select_face_hit(
        &scene,
        ScenePickHit {
            layer_index,
            layer_id,
            triangle_index: 0,
            point: Vec3::new(0.25, 0.25, 0.0),
            distance: 10.0,
        },
    ));
    scene.remove(layer_index);
    controller.sync_to_scene(&scene);

    assert_eq!(controller.selected_layer_id(), None);
    assert_eq!(
        controller.selected_faces_for_layer(layer_id),
        None,
        "a removed layer drops its cached marks"
    );
}

#[test]
fn controller_sync_to_scene_clears_selection_when_topology_changes() {
    let Some(mesh) = two_triangle_mesh(Some("sync")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[layer_index].id();
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.select_face_hit(
        &scene,
        ScenePickHit {
            layer_index,
            layer_id,
            triangle_index: 1,
            point: Vec3::new(2.25, 0.25, 0.0),
            distance: 10.0,
        },
    ));

    let Some(single_triangle) = simple_triangle_mesh(Some("single")) else {
        panic!("required test setup or expected result was missing");
    };
    scene.meshes_mut()[0].mesh = Arc::new(single_triangle);
    controller.sync_to_scene(&scene);
    assert_eq!(controller.selected_layer_id(), None);
    assert_eq!(
        controller.selected_faces_for_layer(layer_id),
        None,
        "a topology change drops the cached marks"
    );
}

#[test]
fn controller_sync_to_scene_discards_active_state_and_undo_for_removed_layer() {
    let Some(first_mesh) = simple_triangle_mesh(Some("first")) else {
        panic!("required test setup or expected result was missing");
    };
    let Some(second_mesh) = simple_triangle_mesh(Some("second")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let first_index = scene.add(SceneMesh::new(first_mesh));
    scene.add(SceneMesh::new(second_mesh));
    let layer = scene.meshes()[first_index].clone();
    let mut controller = EditModeController::new(4, 1_000_000);

    let Some(token) = controller.begin_layer_edit(&layer, EditModeCommand::InvertNormals) else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(
        controller.finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    assert_eq!(controller.undo_layer_id(), Some(layer.id()));

    scene.remove(first_index);
    controller.sync_to_scene(&scene);

    assert!(matches!(controller.state(), EditModeState::Inactive));
    assert_eq!(controller.undo_len(), 0);
    assert_eq!(controller.undo_layer_id(), None);
}

#[test]
fn sync_after_transfer_keeps_undo_history_for_a_removed_layer() {
    let Some(first_mesh) = simple_triangle_mesh(Some("first")) else {
        panic!("required test setup or expected result was missing");
    };
    let Some(second_mesh) = simple_triangle_mesh(Some("second")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let first_index = scene.add(SceneMesh::new(first_mesh));
    scene.add(SceneMesh::new(second_mesh));
    let layer = scene.meshes()[first_index].clone();
    let mut controller = EditModeController::new(4, 1_000_000);

    let Some(token) = controller.begin_layer_edit(&layer, EditModeCommand::InvertNormals) else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(
        controller.finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    assert_eq!(controller.undo_len(), 1);

    scene.remove(first_index);
    controller.sync_after_transfer(&scene);
    assert_eq!(controller.undo_len(), 1, "a transfer owns the journal head");
    assert_eq!(controller.selected_layer_id(), None);

    controller.sync_to_scene(&scene);
    assert_eq!(
        controller.undo_len(),
        0,
        "plain sync clears the removed layer's history"
    );
}

#[test]
fn removing_a_layer_keeps_redo_of_the_others() {
    let Some(first_mesh) = simple_triangle_mesh(Some("first")) else {
        panic!("required test setup or expected result was missing");
    };
    let Some(second_mesh) = simple_triangle_mesh(Some("second")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let first_index = scene.add(SceneMesh::new(first_mesh));
    let second_index = scene.add(SceneMesh::new(second_mesh));
    let first = scene.meshes()[first_index].clone();
    let second = scene.meshes()[second_index].clone();
    let mut controller = EditModeController::new(8, 1_000_000);

    let Some(token) = controller.begin_layer_edit(&first, EditModeCommand::InvertNormals) else {
        panic!("first edit starts");
    };
    assert_eq!(
        controller.finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    let Some(token) = controller.begin_layer_edit(&second, EditModeCommand::InvertNormals) else {
        panic!("second edit starts");
    };
    assert_eq!(
        controller.finish_layer_edit_success(token),
        BusyFinish::Applied
    );

    scene.remove(first_index);
    controller.sync_to_scene(&scene);
    assert!(
        controller.undo_last_layer_edit(&second).is_some(),
        "the live layer edit must still undo"
    );
    assert!(
        controller
            .next_history_step(HistoryDirection::Redo)
            .is_some(),
        "undoing the live layer leaves a redo step before sync"
    );
    controller.sync_to_scene(&scene);
    assert!(
        controller
            .next_history_step(HistoryDirection::Redo)
            .is_some(),
        "sync must not discard the live layer's redo step"
    );
}

#[test]
fn scene_sync_keeps_a_pending_edit_while_busy() {
    let Some(first_mesh) = simple_triangle_mesh(Some("first")) else {
        panic!("required test setup or expected result was missing");
    };
    let Some(live_mesh) = simple_triangle_mesh(Some("live")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let first_index = scene.add(SceneMesh::new(first_mesh));
    let live_index = scene.add(SceneMesh::new(live_mesh));
    let first = scene.meshes()[first_index].clone();
    let live = scene.meshes()[live_index].clone();
    let mut controller = EditModeController::new(8, 1_000_000);

    let Some(token) = controller.begin_layer_edit(&first, EditModeCommand::InvertNormals) else {
        panic!("history step starts");
    };
    assert_eq!(
        controller.finish_layer_edit_success(token),
        BusyFinish::Applied
    );

    scene.remove(first_index);
    let live_now = scene.meshes()[0].clone();
    assert_eq!(live_now.id(), live.id());
    let Some(token) = controller.begin_layer_edit(&live_now, EditModeCommand::Sculpt) else {
        panic!("live edit starts");
    };
    controller.sync_to_scene(&scene);
    assert_eq!(
        controller.finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    assert!(
        controller.last_edit_undoable(),
        "a busy edit's pending snapshot must survive sync_to_scene"
    );
    assert_eq!(
        controller.undo_layer_id(),
        Some(live_now.id()),
        "the completed edit on the live layer must be undoable"
    );
}
