//! Controller object-mode and scene-scope tests.

use occluview_core::{Scene, SceneMesh};

use crate::app::workspace::history::WorkspaceHistory;
use crate::app::workspace::id::SceneKey;
use occluview_core::test_support::simple_triangle_mesh;

use super::super::*;
use super::controller::two_object_soup_mesh;

#[test]
fn object_mode_resets_when_the_session_ends() {
    let mesh =
        two_object_soup_mesh("reset").expect("required test setup or expected result was missing");
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer = scene.meshes()[layer_index].clone();
    let mut controller = EditModeController::new(4, 1_000_000);

    assert!(controller.begin_face_selection(&layer, &scene));
    assert!(controller.set_object_mode(true));
    assert!(controller.object_mode());
    controller.finish_edit_session();
    assert!(!controller.object_mode());
    assert!(!controller.lasso_armed());

    assert!(controller.begin_face_selection(&layer, &scene));
    assert!(!controller.object_mode());
    assert!(controller.lasso_armed());

    assert!(controller.set_object_mode(true));
    assert!(controller.cancel_edit_session().is_some());
    assert!(!controller.object_mode());
    assert!(!controller.lasso_armed());
}

#[test]
fn rebind_scene_scope_drops_session_and_old_scope_history() {
    let history = WorkspaceHistory::shared(4, 1_000_000);
    let old_scope = SceneKey::INITIAL;
    let new_scope = SceneKey::from_raw_for_test(1, 2)
        .expect("required test setup or expected result was missing");
    let observer = EditModeController::new_for_scene(history.clone(), old_scope, 4, 1_000_000);
    let mut controller = EditModeController::new_for_scene(history, old_scope, 4, 1_000_000);
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(
        simple_triangle_mesh(Some("first")).expect("valid mesh"),
    ));
    let layer = scene.meshes()[index].clone();
    assert!(controller.begin_face_selection(&layer, &scene));
    let token = controller
        .begin_layer_edit(&layer, EditModeCommand::InvertNormals)
        .expect("required test setup or expected result was missing");
    assert_eq!(
        controller.finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    assert_eq!(controller.undo_len(), 1);
    assert_eq!(observer.undo_len(), 1);

    controller.rebind_scene_scope(new_scope);

    assert!(!controller.has_active_session());
    assert_eq!(controller.selected_layer_id(), None);
    assert_eq!(controller.undo_len(), 0);
    assert_eq!(observer.undo_len(), 0);
}
