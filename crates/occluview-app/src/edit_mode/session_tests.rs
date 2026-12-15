#![allow(clippy::expect_used)]
//! Session lifecycle, sync re-arming, redo and no-op controller tests.

use std::sync::Arc;

use glam::Vec3;
use occluview_core::test_support::{simple_triangle_mesh, two_triangle_mesh};
use occluview_core::{Mesh, Scene, SceneMesh, Vertex};

use crate::app::workspace::history::WorkspaceHistory;
use crate::app::workspace::id::SceneKey;

use super::*;

fn check_stale_completion(
    structural: bool,
    finish: impl FnOnce(&mut EditModeController, EditSessionToken, &Scene) -> BusyFinish,
) {
    let layer = SceneMesh::new(simple_triangle_mesh(Some("before")).expect("valid triangle mesh"));
    let mut scene = Scene::new();
    scene.add(layer.clone());
    let mut controller = EditModeController::new(4, 1_000_000);
    let old_token = controller
        .begin_layer_edit(&layer, EditModeCommand::InvertNormals)
        .expect("first edit starts");
    assert_eq!(
        controller.finish_layer_edit_success(old_token),
        BusyFinish::Applied
    );
    assert!(controller.undo_last_layer_edit(&layer).is_some());
    let redo_before = controller.next_history_step(HistoryDirection::Redo);

    let token = if structural {
        controller.begin_scene_edit(&scene, layer.id(), EditModeCommand::CutSelectionToNewLayer)
    } else {
        controller.begin_layer_edit(&layer, EditModeCommand::InvertNormals)
    }
    .expect("second edit starts");
    let pending_before = controller.pending_history_command;
    assert!(pending_before.is_some());
    let bytes_before = controller.history.borrow().used_bytes();
    let state_before = controller.state.clone();

    assert_eq!(
        finish(&mut controller, old_token, &scene),
        BusyFinish::Stale
    );
    assert_eq!(controller.state, state_before);
    assert_eq!(controller.pending_history_command, pending_before);
    assert!(controller.last_edit_undoable());
    assert_eq!(controller.history.borrow().used_bytes(), bytes_before);
    assert_eq!(controller.undo_len(), 0);
    assert_eq!(
        controller.next_history_step(HistoryDirection::Redo),
        redo_before
    );

    if structural {
        scene.add(SceneMesh::new(Mesh::empty()));
        assert_eq!(
            controller.finish_scene_edit_success(token, &scene),
            BusyFinish::Applied
        );
        let StructuralHistoryStep::Restored(restored) =
            controller.undo_last_scene_edit(&scene, layer.id())
        else {
            panic!("the current structural edit must remain undoable");
        };
        assert_eq!(restored.meshes().len(), 1);
    } else {
        assert_eq!(
            controller.finish_layer_edit_success(token),
            BusyFinish::Applied
        );
        assert!(controller.undo_last_layer_edit(&layer).is_some());
    }
}

#[test]
fn stale_completion_of_layer_edit_preserves_pending_history() {
    check_stale_completion(false, |controller, token, _| {
        controller.finish_layer_edit_success(token)
    });
}

#[test]
fn stale_completion_of_scene_edit_preserves_pending_history() {
    check_stale_completion(true, EditModeController::finish_scene_edit_success);
}

#[test]
fn stale_completion_error_preserves_pending_history() {
    check_stale_completion(false, |controller, token, _| {
        controller.finish_edit_error(token, "outdated result".to_string())
    });
}

#[test]
fn stale_completion_noop_preserves_pending_history() {
    check_stale_completion(false, |controller, token, _| {
        controller.finish_edit_noop(token)
    });
}

#[test]
fn begin_face_selection_captures_baseline_scene_once_per_session() {
    let Some(mesh) = two_triangle_mesh(Some("baseline")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer = scene.meshes()[layer_index].clone();
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.begin_face_selection(&layer, &scene));
    let Some(replacement) = simple_triangle_mesh(Some("replacement")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut changed_scene = scene.clone();
    changed_scene.meshes_mut()[layer_index].mesh = Arc::new(replacement);
    assert!(controller.begin_face_selection(
        &changed_scene.meshes()[layer_index],
        &changed_scene
    ));
    let Some(restored) = controller.cancel_edit_session() else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(restored.meshes().len(), 1);
    assert_eq!(
        restored.meshes()[0].mesh.triangle_count(),
        layer.mesh.triangle_count()
    );
    assert!(controller.cancel_edit_session().is_none());
}

#[test]
fn cancel_baseline_is_retained_even_above_the_history_target() {
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(
        simple_triangle_mesh(Some("baseline")).expect("valid mesh"),
    ));
    let layer = scene.meshes()[index].clone();
    let mut controller = EditModeController::new(4, 0);
    assert!(controller.begin_face_selection(&layer, &scene));
    assert!(controller.take_session_start_failure().is_none());
    let restored = controller
        .cancel_edit_session()
        .expect("Cancel retains the baseline");
    assert_eq!(restored.meshes()[0].id(), layer.id());
    assert!(Arc::ptr_eq(
        &restored.meshes()[0].mesh,
        &layer.mesh
    ));
    assert_eq!(controller.history.borrow().used_bytes(), 0);
}

#[test]
fn finish_edit_session_keeps_undo_history_for_stepwise_undo() {
    let Some(before_mesh) = simple_triangle_mesh(Some("before")) else {
        panic!("required test setup or expected result was missing");
    };
    let Some(after_mesh) = simple_triangle_mesh(Some("after")) else {
        panic!("required test setup or expected result was missing");
    };
    let layer = SceneMesh::new(before_mesh);
    let mut current = layer.clone();
    current.mesh = Arc::new(after_mesh);
    let mut scene = Scene::new();
    scene.add(layer.clone());
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.begin_face_selection(&layer, &scene));
    let Some(token) = controller.begin_layer_edit(&layer, EditModeCommand::InvertNormals) else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(
        controller.finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    assert!(controller.is_dirty());
    assert_eq!(controller.undo_len(), 1);

    controller.finish_edit_session();

    assert!(!controller.is_dirty());
    assert_eq!(controller.undo_len(), 1);
    assert_eq!(controller.undo_layer_id(), Some(layer.id()));
    assert!(controller.cancel_edit_session().is_none());
    let restored = controller.undo_last_layer_edit(&current);
    assert!(restored.is_some());
}

#[test]
fn cancel_edit_session_reverts_structural_edit_and_clears_history() {
    let Some(mesh) = two_triangle_mesh(Some("session")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[layer_index].id();
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.begin_face_selection(&scene.meshes()[layer_index], &scene));
    let Some(token) =
        controller.begin_scene_edit(&scene, layer_id, EditModeCommand::CutSelectionToNewLayer)
    else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(
        controller.finish_scene_edit_success(token, &scene),
        BusyFinish::Applied
    );
    scene.add(SceneMesh::new(Mesh::empty()));
    assert_eq!(scene.meshes().len(), 2);
    assert!(controller.is_dirty());

    let Some(restored) = controller.cancel_edit_session() else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(restored.meshes().len(), 1);
    assert_eq!(restored.meshes()[0].id(), layer_id);
    assert!(!controller.is_dirty());
    assert_eq!(controller.undo_len(), 0);
    assert_eq!(controller.undo_layer_id(), None);
}

#[test]
fn is_busy_reflected_in_panel_state_machine() {
    let layer = SceneMesh::new(Mesh::empty());
    let mut scene = Scene::new();
    scene.add(layer.clone());
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(!controller.is_busy());
    let Some(token) = controller.begin_layer_edit(&layer, EditModeCommand::InvertNormals) else {
        panic!("required test setup or expected result was missing");
    };
    assert!(controller.is_busy());
    assert_eq!(
        controller.finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    assert!(!controller.is_busy());
}

#[test]
fn begin_face_selection_is_refused_while_an_edit_is_busy() {
    let layer = SceneMesh::new(simple_triangle_mesh(Some("busy")).expect("valid triangle mesh"));
    let mut scene = Scene::new();
    scene.add(layer.clone());
    let mut controller = EditModeController::new(4, 1_000_000);

    let token = controller
        .begin_layer_edit(&layer, EditModeCommand::InvertNormals)
        .expect("edit starts");
    assert!(!controller.begin_face_selection(&layer, &scene));
    assert!(!controller.has_active_session());
    assert_eq!(
        controller.finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    assert!(controller.begin_face_selection(&layer, &scene));
    assert!(controller.has_active_session());
}

#[test]
fn begin_face_selection_refuses_empty_and_point_cloud_layers() {
    let mut scene = Scene::new();
    let empty = scene.add(SceneMesh::new(Mesh::empty()));
    let cloud = scene.add(SceneMesh::new(Mesh::point_cloud(
        Some("cloud".into()),
        vec![Vertex::at(Vec3::ZERO)],
    )));
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(!controller.begin_face_selection(&scene.meshes()[empty], &scene));
    assert!(!controller.begin_face_selection(&scene.meshes()[cloud], &scene));
    assert!(controller.take_session_start_failure().is_none());
    assert!(!controller.has_active_session());
}

#[test]
fn sync_to_scene_rearms_empty_selection_between_session_ops() {
    let Some(mesh) = two_triangle_mesh(Some("session")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer = scene.meshes()[layer_index].clone();
    let layer_id = layer.id();
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.begin_face_selection(&layer, &scene));
    assert!(controller.select_all_faces());

    let Some(token) = controller.begin_layer_edit(&layer, EditModeCommand::DeleteSelectedFaces)
    else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(
        controller.finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    let Some(single_triangle) = simple_triangle_mesh(Some("after-op")) else {
        panic!("required test setup or expected result was missing");
    };
    scene.meshes_mut()[layer_index].mesh = Arc::new(single_triangle);
    controller.sync_to_scene(&scene);

    assert_eq!(controller.selected_layer_id(), Some(layer_id));
    assert_eq!(controller.selected_face_count(), 0);
    assert!(controller.select_all_faces());
    assert_eq!(controller.selected_face_count(), 1);

    let current = scene.meshes()[layer_index].clone();
    let Some(token) = controller.begin_layer_edit(&current, EditModeCommand::CloseHoles) else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(
        controller.finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    controller.sync_to_scene(&scene);
    assert_eq!(controller.selected_layer_id(), Some(layer_id));
    assert!(controller.is_dirty());
    assert_eq!(controller.undo_len(), 2);
}

#[test]
fn redo_reapplies_undone_layer_edit_and_new_op_clears_redo() {
    let Some(before_mesh) = simple_triangle_mesh(Some("before")) else {
        panic!("required test setup or expected result was missing");
    };
    let Some(after_mesh) = two_triangle_mesh(Some("after")) else {
        panic!("required test setup or expected result was missing");
    };
    let layer = SceneMesh::new(before_mesh);
    let mut edited = layer.clone();
    edited.mesh = Arc::new(after_mesh);
    let mut controller = EditModeController::new(4, 1_000_000);

    let Some(token) = controller.begin_layer_edit(&layer, EditModeCommand::CloseHoles) else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(
        controller.finish_layer_edit_success(token),
        BusyFinish::Applied
    );

    let Some(undone) = controller.undo_last_layer_edit(&edited) else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(undone.mesh.triangle_count(), 1);
    assert_eq!(controller.redo_layer_id(), Some(layer.id()));
    let Some(redone) = controller.redo_last_layer_edit(&undone) else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(redone.mesh.triangle_count(), 2);
    assert!(controller.is_dirty());

    let Some(undone) = controller.undo_last_layer_edit(&redone) else {
        panic!("required test setup or expected result was missing");
    };
    let Some(token) = controller.begin_layer_edit(&undone, EditModeCommand::InvertNormals) else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(
        controller.finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    assert_eq!(controller.redo_layer_id(), None);
    assert!(controller.redo_last_layer_edit(&undone).is_none());
}

#[test]
fn noop_finish_discards_snapshot_and_keeps_marks() {
    let Some(mesh) = two_triangle_mesh(Some("noop")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer = scene.meshes()[layer_index].clone();
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.begin_face_selection(&layer, &scene));
    assert!(controller.select_all_faces());
    let Some(token) = controller.begin_layer_edit(&layer, EditModeCommand::CloseHoles) else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(
        controller.finish_edit_noop(token),
        BusyFinish::Applied
    );
    controller.sync_to_scene(&scene);

    assert_eq!(controller.undo_len(), 0);
    assert!(!controller.is_dirty());
    assert_eq!(controller.selected_layer_id(), Some(layer.id()));
    assert_eq!(controller.selected_face_count(), 2);
}

#[test]
fn noop_finish_clears_busy_state() {
    let layer = SceneMesh::new(Mesh::empty());
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(!controller.is_busy());
    let Some(token) = controller.begin_layer_edit(&layer, EditModeCommand::InvertNormals) else {
        panic!("required test setup or expected result was missing");
    };
    assert!(controller.is_busy());
    assert_eq!(
        controller.finish_edit_noop(token),
        BusyFinish::Applied
    );
    assert!(!controller.is_busy());
}

#[test]
fn matching_error_discards_pending_snapshot_without_history() {
    let layer = SceneMesh::new(Mesh::empty());
    let mut controller = EditModeController::new(4, 1_000_000);
    let token = controller
        .begin_layer_edit(&layer, EditModeCommand::InvertNormals)
        .expect("edit starts");
    assert!(controller.pending_history_command.is_some());
    assert!(controller.history.borrow().used_bytes() > 0);
    assert_eq!(
        controller.finish_edit_error(token, "failed".to_string()),
        BusyFinish::Applied
    );
    assert!(controller.pending_history_command.is_none());
    assert!(!controller.last_edit_undoable());
    assert!(!controller.is_busy());
    assert_eq!(controller.undo_len(), 0);
    assert_eq!(controller.history.borrow().used_bytes(), 0);
}

#[test]
fn sync_to_scene_does_not_rearm_selection_after_done_or_cancel() {
    let Some(mesh) = two_triangle_mesh(Some("done")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer = scene.meshes()[layer_index].clone();
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.begin_face_selection(&layer, &scene));
    controller.finish_edit_session();
    controller.sync_to_scene(&scene);
    assert_eq!(controller.selected_layer_id(), None);

    assert!(controller.begin_face_selection(&layer, &scene));
    assert!(controller.cancel_edit_session().is_some());
    controller.sync_to_scene(&scene);
    assert_eq!(controller.selected_layer_id(), None);
}

#[test]
fn mixed_structural_and_layer_history_unwinds_in_order_and_cancel_reverts_all() {
    let Some(mesh) = two_triangle_mesh(Some("mixed")) else {
        panic!("required test setup or expected result was missing");
    };
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer = scene.meshes()[layer_index].clone();
    let layer_id = layer.id();
    let mut controller = EditModeController::new(8, 10_000_000);

    assert!(controller.begin_face_selection(&layer, &scene));
    let Some(token) = controller.begin_layer_edit(&layer, EditModeCommand::InvertNormals) else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(
        controller.finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    let Some(token) =
        controller.begin_scene_edit(&scene, layer_id, EditModeCommand::CutSelectionToNewLayer)
    else {
        panic!("required test setup or expected result was missing");
    };
    scene.add(SceneMesh::new(Mesh::empty()));
    assert_eq!(
        controller.finish_scene_edit_success(token, &scene),
        BusyFinish::Applied
    );
    assert_eq!(controller.undo_len(), 2);

    let step = controller.undo_last_scene_edit(&scene, layer_id);
    assert!(
        matches!(step, StructuralHistoryStep::Restored(_)),
        "an unchanged layer set should restore the structural snapshot"
    );
    let StructuralHistoryStep::Restored(restored_scene) = step else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(restored_scene.meshes().len(), 1);
    let current = restored_scene.meshes()[0].clone();
    assert!(controller.undo_last_layer_edit(&current).is_some());
    assert_eq!(controller.undo_len(), 0);

    let Some(baseline) = controller.cancel_edit_session() else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(baseline.meshes().len(), 1);
    assert_eq!(baseline.meshes()[0].id(), layer_id);
}

#[test]
fn oversized_snapshot_keeps_undo_redo_and_noop_does_not_displace_it() {
    let layer = SceneMesh::new(two_triangle_mesh(Some("large")).expect("valid mesh"));
    let mut controller = EditModeController::new(8, 1);
    let token = controller
        .begin_layer_edit(&layer, EditModeCommand::InvertNormals)
        .expect("edit starts");
    assert_eq!(
        controller.finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    assert_eq!(controller.undo_layer_id(), Some(layer.id()));
    let token = controller
        .begin_layer_edit(&layer, EditModeCommand::CloseHoles)
        .expect("edit starts");
    assert_eq!(
        controller.finish_edit_noop(token),
        BusyFinish::Applied
    );
    assert_eq!(controller.undo_layer_id(), Some(layer.id()));
    let restored = controller
        .undo_last_layer_edit(&layer)
        .expect("large step can undo");
    assert!(controller.redo_last_layer_edit(&restored).is_some());
}

#[test]
fn noop_finish_keeps_an_already_dirty_session_dirty() {
    let layer = SceneMesh::new(Mesh::empty());
    let mut controller = EditModeController::new(4, 1_000_000);
    let token = controller
        .begin_layer_edit(&layer, EditModeCommand::InvertNormals)
        .expect("first edit starts");
    assert_eq!(
        controller.finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    assert!(controller.is_dirty());
    let token = controller
        .begin_layer_edit(&layer, EditModeCommand::CloseHoles)
        .expect("second edit starts");
    assert_eq!(controller.finish_edit_noop(token), BusyFinish::Applied);
    assert!(controller.is_dirty());
    assert_eq!(controller.undo_len(), 1);
}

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
    let mut first = EditModeController::new_for_scene(
        history.clone(),
        SceneKey::INITIAL,
        4,
        1_000_000,
    );
    let mut second = EditModeController::new_for_scene(
        history,
        SceneKey::INITIAL,
        4,
        1_000_000,
    );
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
    let layer = SceneMesh::new(
        simple_triangle_mesh(Some("canceled")).expect("valid triangle mesh"),
    );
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
