//! Session baseline tests: lasso/through defaults, baseline preservation, and close.

use occluview_core::test_support::{simple_triangle_mesh, two_triangle_mesh};
use occluview_core::{Scene, SceneMesh};

use crate::app::workspace::history::WorkspaceHistory;
use crate::app::workspace::id::SceneKey;

use super::super::test_fixtures::pick_hit;
use super::super::*;

#[test]
fn begin_face_selection_arms_lasso_by_default_and_resets_between_sessions() {
    let Some(mesh) = two_triangle_mesh(Some("armed")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer = scene.meshes()[layer_index].clone();
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(!controller.lasso_armed());

    assert!(controller.begin_face_selection(&layer, &scene));
    assert!(controller.lasso_armed());

    assert!(controller.set_lasso_armed(false));
    assert!(!controller.lasso_armed());

    controller.finish_edit_session();
    assert!(!controller.lasso_armed());
    assert!(controller.begin_face_selection(&layer, &scene));
    assert!(controller.lasso_armed());

    assert!(controller.set_lasso_armed(false));
    assert!(controller.cancel_edit_session().is_some());
    assert!(!controller.lasso_armed());
    assert!(controller.begin_face_selection(&layer, &scene));
    assert!(controller.lasso_armed());
}

#[test]
fn begin_face_selection_defaults_to_through_mesh_and_resets_between_sessions() {
    let Some(mesh) = two_triangle_mesh(Some("through")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer = scene.meshes()[layer_index].clone();
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.begin_face_selection(&layer, &scene));
    assert!(controller.through_mesh());

    assert!(controller.set_through_mesh(false));
    assert!(!controller.through_mesh());

    controller.finish_edit_session();
    assert!(controller.begin_face_selection(&layer, &scene));
    assert!(controller.through_mesh());

    assert!(controller.set_through_mesh(false));
    assert!(controller.cancel_edit_session().is_some());
    assert!(controller.begin_face_selection(&layer, &scene));
    assert!(controller.through_mesh());
}

#[test]
fn sync_to_scene_preserves_baseline_when_active_layer_disappears() {
    let Some(mesh) = simple_triangle_mesh(Some("gone")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer = scene.meshes()[layer_index].clone();
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.begin_face_selection(&layer, &scene));
    assert!(controller.cancel_edit_session().is_some());
    assert!(controller.begin_face_selection(&layer, &scene));
    scene.remove(layer_index);
    controller.sync_to_scene(&scene);
    let Some(restored) = controller.cancel_edit_session() else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(restored.meshes().len(), 1);
    assert_eq!(restored.meshes()[0].id(), layer.id());
}

#[test]
fn baseline_failure_leaves_no_half_open_session() {
    let history = WorkspaceHistory::shared(4, 1_000_000);
    let mut first =
        EditModeController::new_for_scene(history.clone(), SceneKey::INITIAL, 4, 1_000_000);
    let mut second = EditModeController::new_for_scene(history, SceneKey::INITIAL, 4, 1_000_000);
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(
        simple_triangle_mesh(Some("shared")).expect("valid triangle mesh"),
    ));
    let layer = scene.meshes()[index].clone();

    assert!(first.begin_face_selection(&layer, &scene));
    assert!(!second.begin_face_selection(&layer, &scene));
    assert_eq!(
        second.take_session_start_failure(),
        Some(EditSessionStartFailure::HistoryCapacityUnavailable)
    );
    assert!(!second.has_active_session());
    assert_eq!(second.selected_layer_id(), None);
    assert_eq!(second.undo_len(), 0);
    assert!(first.has_active_session());
    assert!(first.cancel_edit_session().is_some());
}

#[test]
fn cancel_after_history_scope_close_leaves_no_open_session() {
    let layer = SceneMesh::new(simple_triangle_mesh(Some("closed")).expect("valid triangle mesh"));
    let mut scene = Scene::new();
    scene.add(layer.clone());
    let mut controller = EditModeController::new(4, 1_000_000);
    assert!(controller.begin_face_selection(&layer, &scene));
    controller
        .history
        .borrow_mut()
        .close_scope(controller.history_scope);
    assert!(controller.cancel_edit_session().is_none());
    assert!(!controller.has_active_session());
    assert_eq!(controller.selected_layer_id(), None);
    assert!(!controller.is_dirty());
    assert!(!controller.lasso_armed());
}

#[test]
fn completion_after_cancel_is_not_busy_and_leaves_no_history() {
    let layer =
        SceneMesh::new(simple_triangle_mesh(Some("canceled")).expect("valid triangle mesh"));
    let mut scene = Scene::new();
    scene.add(layer.clone());
    let mut controller = EditModeController::new(4, 1_000_000);
    assert!(controller.begin_face_selection(&layer, &scene));
    let token = controller
        .begin_layer_edit(&layer, EditModeCommand::InvertNormals)
        .expect("layer edit starts");
    assert!(controller.cancel_edit_session().is_some());
    assert_eq!(
        controller.finish_layer_edit_success(token),
        BusyFinish::NotBusy
    );
    assert!(!controller.is_busy());
    assert!(!controller.is_dirty());
    assert!(!controller.has_active_session());
    assert_eq!(controller.undo_len(), 0);
}

#[test]
fn failed_session_start_keeps_existing_marks() {
    let history = WorkspaceHistory::shared(4, 1_000_000);
    let mut first =
        EditModeController::new_for_scene(history.clone(), SceneKey::INITIAL, 4, 1_000_000);
    let mut second = EditModeController::new_for_scene(history, SceneKey::INITIAL, 4, 1_000_000);
    let Some(mesh) = two_triangle_mesh(Some("shared")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(mesh));
    let layer = scene.meshes()[index].clone();

    assert!(second.select_face_hit_with_mode(&scene, pick_hit(index, layer.id(), 0), false));
    assert_eq!(
        second
            .selected_faces_for_layer(layer.id())
            .map(|selection| selection.selected_count()),
        Some(1)
    );
    assert!(first.begin_face_selection(&layer, &scene));
    assert!(!second.begin_face_selection(&layer, &scene));
    assert_eq!(
        second
            .selected_faces_for_layer(layer.id())
            .map(|selection| selection.selected_count()),
        Some(1),
        "a failed session start must keep marks made before the call"
    );
}
