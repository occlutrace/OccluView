//! Layer transfer history tests: move history, scene sessions, and undo steps.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use occluview_core::{Mesh, Scene, SceneMesh};

use crate::app::workspace::commands::{LayerIds, TransferDestination};
use crate::app::workspace::history::{HistoryDirection, HistoryStepKind};
use crate::app::workspace::input::{GestureKind, PointerButtons};
use crate::app::workspace::layout::WorkspaceLayout;
use crate::app::workspace::state::SceneSession;
use crate::edit_mode::{BusyFinish, EditModeCommand};
use crate::scene_loading::{SceneLoadMode, SceneLoadRequest};

use super::{
    app_with_layer, move_to_new_scene, reserved_destination, scene, scene_mut, top_step_kind,
};

#[test]
fn transfer_undo_keeps_previously_committed_scene_history() {
    let (mut app, source, layer_id, _) = app_with_layer();
    let layer = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .unwrap()
        .meshes()[0]
        .clone();
    let token = app.workspace.scenes[0]
        .document
        .edit_mode
        .begin_layer_edit(&layer, EditModeCommand::InvertNormals)
        .unwrap();
    assert_eq!(
        app.workspace.scenes[0]
            .document
            .edit_mode
            .finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    app.workspace.scenes[0]
        .document
        .edit_mode
        .finish_edit_session();

    let destination = move_to_new_scene(&mut app, source, layer_id);
    assert_eq!(
        top_step_kind(&app, source, HistoryDirection::Undo),
        HistoryStepKind::Transfer
    );

    app.navigate_workspace_history(destination, HistoryDirection::Undo)
        .unwrap();
    let previous = app
        .workspace
        .history
        .borrow()
        .top_step(Some(source), HistoryDirection::Undo)
        .unwrap();
    assert_eq!(previous.kind, HistoryStepKind::LayerEdit { layer_id });
}

#[test]
fn undo_preserves_a_touched_auto_created_destination_for_redo() {
    let (mut app, source, layer_id, _) = app_with_layer();
    let destination = move_to_new_scene(&mut app, source, layer_id);
    let destination_scene = scene_mut(&mut app, destination);
    destination_scene.name = "Edited destination".to_owned();
    destination_scene.preserve_on_transfer_undo = true;

    app.navigate_workspace_history(destination, HistoryDirection::Undo)
        .unwrap();
    let retained = scene(&app, destination);
    assert_eq!(retained.name, "Edited destination");
    assert!(retained.preserve_on_transfer_undo);
    assert!(
        retained
            .document
            .scene
            .as_ref()
            .unwrap()
            .meshes()
            .is_empty()
    );

    app.navigate_workspace_history(source, HistoryDirection::Redo)
        .unwrap();
    assert_eq!(app.workspace.scenes.len(), 2);
    let retained = scene(&app, destination);
    assert_eq!(retained.name, "Edited destination");
    assert_eq!(
        retained.document.scene.as_ref().unwrap().meshes()[0].id(),
        layer_id
    );
}

#[test]
fn undo_preserves_auto_created_destination_with_changed_paths() {
    let (mut app, source, layer_id, _) = app_with_layer();
    let destination = move_to_new_scene(&mut app, source, layer_id);
    scene_mut(&mut app, destination).document.current_paths =
        vec![PathBuf::from("changed-destination.stl")];

    app.navigate_workspace_history(destination, HistoryDirection::Undo)
        .unwrap();
    assert_eq!(app.workspace.scenes.len(), 2);
    assert!(
        scene(&app, destination)
            .document
            .scene
            .as_ref()
            .unwrap()
            .meshes()
            .is_empty()
    );
    assert_eq!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .unwrap()
            .meshes()[0]
            .id(),
        layer_id
    );
}

#[test]
fn auto_created_destination_with_later_transfer_redo_keeps_both_commands_navigable() {
    let (mut app, source, layer_a, _) = app_with_layer();
    let layer_b = SceneMesh::new(Arc::new(Mesh::empty()));
    let layer_b_id = layer_b.id();
    let source_document = &mut app.workspace.scenes[0].document;
    source_document.current_paths = vec![PathBuf::from("scan-a.stl"), PathBuf::from("scan-b.stl")];
    source_document.live_scene_mut().unwrap().add(layer_b);

    let destination = move_to_new_scene(&mut app, source, layer_a);
    app.transfer_layers(
        source,
        TransferDestination::Existing(destination),
        LayerIds::one(layer_b_id),
    )
    .unwrap();

    app.navigate_workspace_history(destination, HistoryDirection::Undo)
        .unwrap();
    app.navigate_workspace_history(destination, HistoryDirection::Undo)
        .unwrap();

    assert_eq!(app.workspace.scenes.len(), 2);
    let retained = scene(&app, destination);
    assert!(
        retained
            .document
            .scene
            .as_ref()
            .unwrap()
            .meshes()
            .is_empty()
    );

    app.navigate_workspace_history(source, HistoryDirection::Redo)
        .unwrap();
    assert_eq!(app.workspace.scenes.len(), 2);
    assert_eq!(app.workspace.scenes[1].key, destination);
    assert!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .unwrap()
            .meshes()
            .iter()
            .any(|layer| layer.id() == layer_b_id)
    );

    app.navigate_workspace_history(destination, HistoryDirection::Redo)
        .unwrap();
    let destination_scene = scene(&app, destination)
        .document
        .scene
        .as_ref()
        .unwrap()
        .clone();
    assert!(
        destination_scene
            .meshes()
            .iter()
            .any(|layer| layer.id() == layer_a)
    );
    assert!(
        destination_scene
            .meshes()
            .iter()
            .any(|layer| layer.id() == layer_b_id)
    );
}

#[test]
fn undone_local_edit_keeps_auto_created_destination_for_transfer_redo() {
    let (mut app, source, layer_id, original_mesh) = app_with_layer();
    let destination = move_to_new_scene(&mut app, source, layer_id);
    let changed_mesh = begin_edited_destination_session(&mut app, destination);

    app.navigate_workspace_history(destination, HistoryDirection::Undo)
        .unwrap();
    assert!(Arc::ptr_eq(
        &scene(&app, destination)
            .document
            .scene
            .as_ref()
            .unwrap()
            .meshes()[0]
            .mesh,
        &original_mesh
    ));
    app.navigate_workspace_history(destination, HistoryDirection::Undo)
        .unwrap();
    assert_eq!(app.workspace.scenes.len(), 2);
    assert!(
        scene(&app, destination)
            .document
            .scene
            .as_ref()
            .unwrap()
            .meshes()
            .is_empty()
    );

    app.navigate_workspace_history(source, HistoryDirection::Redo)
        .unwrap();
    assert_eq!(app.workspace.scenes.len(), 2);
    assert_eq!(app.workspace.scenes[1].key, destination);
    assert_eq!(
        scene(&app, destination)
            .document
            .scene
            .as_ref()
            .unwrap()
            .meshes()[0]
            .id(),
        layer_id
    );
    assert!(Arc::ptr_eq(
        &scene(&app, destination)
            .document
            .scene
            .as_ref()
            .unwrap()
            .meshes()[0]
            .mesh,
        &original_mesh
    ));
    app.navigate_workspace_history(destination, HistoryDirection::Redo)
        .unwrap();
    assert!(Arc::ptr_eq(
        &scene(&app, destination)
            .document
            .scene
            .as_ref()
            .unwrap()
            .meshes()[0]
            .mesh,
        &changed_mesh
    ));
}

fn begin_edited_destination_session(
    app: &mut crate::app::OccluViewApp,
    destination: crate::app::workspace::id::SceneKey,
) -> Arc<Mesh> {
    let layer = scene(app, destination)
        .document
        .scene
        .as_ref()
        .unwrap()
        .meshes()[0]
        .clone();
    let token = scene_mut(app, destination)
        .document
        .edit_mode
        .begin_layer_edit(&layer, EditModeCommand::InvertNormals)
        .unwrap();
    let changed_mesh = Arc::new(Mesh::empty());
    scene_mut(app, destination)
        .document
        .live_scene_mut()
        .unwrap()
        .meshes_mut()[0]
        .mesh = Arc::clone(&changed_mesh);
    assert_eq!(
        scene_mut(app, destination)
            .document
            .edit_mode
            .finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    scene_mut(app, destination)
        .document
        .edit_mode
        .finish_edit_session();
    changed_mesh
}

#[test]
fn edit_checkpoint_in_either_participant_blocks_linked_undo() {
    let (mut app, source, layer_id, _) = app_with_layer();
    let destination = move_to_new_scene(&mut app, source, layer_id);
    let checkpoint = app
        .workspace
        .history
        .borrow_mut()
        .begin_edit_checkpoint(Some(destination), Scene::new(), 1)
        .unwrap();

    assert!(
        app.navigate_workspace_history(source, HistoryDirection::Undo)
            .is_err()
    );
    assert_eq!(app.workspace.scenes.len(), 2);
    assert_eq!(
        top_step_kind(&app, source, HistoryDirection::Undo),
        HistoryStepKind::Transfer
    );
    assert!(
        app.workspace
            .history
            .borrow_mut()
            .cancel_edit_checkpoint(checkpoint)
            .is_some()
    );
}

#[test]
fn edit_checkpoint_in_source_scene_blocks_linked_undo_from_destination() {
    let (mut app, source, layer_id, _) = app_with_layer();
    let destination = move_to_new_scene(&mut app, source, layer_id);
    let checkpoint = app
        .workspace
        .history
        .borrow_mut()
        .begin_edit_checkpoint(Some(source), Scene::new(), 1)
        .unwrap();

    assert!(
        app.navigate_workspace_history(destination, HistoryDirection::Undo)
            .is_err()
    );
    assert_eq!(app.workspace.scenes.len(), 2);
    assert!(
        app.workspace
            .history
            .borrow_mut()
            .cancel_edit_checkpoint(checkpoint)
            .is_some()
    );
    assert_eq!(
        top_step_kind(&app, source, HistoryDirection::Undo),
        HistoryStepKind::Transfer
    );
}

#[test]
fn pending_load_in_either_participant_blocks_linked_undo() {
    let (mut app, source, layer_id, _) = app_with_layer();
    let destination = move_to_new_scene(&mut app, source, layer_id);
    app.loader.enqueue(SceneLoadRequest {
        scene_key: destination,
        paths: vec![PathBuf::from("scan.stl")],
        source: "test",
        mode: SceneLoadMode::Append,
        content_revision_at_request: 0,
        dirty_at_request: false,
        requested_at: Instant::now(),
    });

    assert!(
        app.navigate_workspace_history(source, HistoryDirection::Undo)
            .is_err()
    );
    assert_eq!(app.workspace.scenes.len(), 2);
    assert_eq!(
        top_step_kind(&app, source, HistoryDirection::Undo),
        HistoryStepKind::Transfer
    );
}

#[test]
fn source_pending_load_blocks_linked_undo() {
    let (mut app, source, layer_id, _) = app_with_layer();
    move_to_new_scene(&mut app, source, layer_id);
    app.loader.enqueue(SceneLoadRequest {
        scene_key: source,
        paths: vec![PathBuf::from("scan.stl")],
        source: "test",
        mode: SceneLoadMode::Append,
        content_revision_at_request: 0,
        dirty_at_request: false,
        requested_at: Instant::now(),
    });

    assert!(
        app.navigate_workspace_history(source, HistoryDirection::Undo)
            .is_err()
    );
    assert_eq!(app.workspace.scenes.len(), 2);
    assert_eq!(
        top_step_kind(&app, source, HistoryDirection::Undo),
        HistoryStepKind::Transfer
    );
}

#[test]
fn undo_returns_activation_to_the_source_scene() {
    let (mut app, source, layer_id, _) = app_with_layer();
    assert_eq!(app.workspace.active_id(), source.id);
    let destination = move_to_new_scene(&mut app, source, layer_id);
    assert_eq!(app.workspace.active_id(), destination.id);

    app.navigate_workspace_history(destination, HistoryDirection::Undo)
        .unwrap();
    assert_eq!(app.workspace.active_id(), source.id);
}

#[test]
fn undo_of_untouched_auto_created_destination_restores_the_single_scene_layout() {
    let (mut app, source, layer_id, _) = app_with_layer();
    let layout_before = app.workspace.layout;
    let saved_split_before = app.workspace.saved_split;
    let destination = move_to_new_scene(&mut app, source, layer_id);
    assert_ne!(app.workspace.layout, layout_before);
    assert!(app.workspace.saved_split.is_some());

    app.navigate_workspace_history(destination, HistoryDirection::Undo)
        .unwrap();
    assert_eq!(app.workspace.scenes.len(), 1);
    assert_eq!(app.workspace.layout, layout_before);
    assert_eq!(app.workspace.saved_split, saved_split_before);
}

#[test]
fn undo_returns_an_uninitialized_destination_to_no_scene() {
    let (mut app, source, layer_id, _) = app_with_layer();
    let (destination, pane) = reserved_destination(&mut app);
    let destination_session = SceneSession::new(
        destination,
        pane,
        "Destination".to_owned(),
        None,
        &app.workspace.history,
    );
    app.workspace.scenes.push(destination_session);
    app.workspace.layout = WorkspaceLayout::SideBySide {
        left: app.workspace.scenes[0].pane,
        right: pane,
        ratio: 0.5,
    };

    app.transfer_layers(
        source,
        TransferDestination::Existing(destination),
        LayerIds::one(layer_id),
    )
    .unwrap();
    assert!(
        app.workspace.scenes[1].render.camera.is_some(),
        "the initialized destination gets a home camera"
    );
    assert!(
        app.workspace.scenes[1]
            .document
            .scene
            .as_ref()
            .unwrap()
            .meshes()
            .iter()
            .any(|layer| layer.id() == layer_id)
    );

    app.navigate_workspace_history(destination, HistoryDirection::Undo)
        .unwrap();
    assert!(app.workspace.scenes[1].document.scene.is_none());
    assert!(
        app.workspace.scenes[1].render.camera.is_none(),
        "a scene restored to no scene must not keep a stale camera"
    );
    assert!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .unwrap()
            .meshes()
            .iter()
            .any(|layer| layer.id() == layer_id)
    );

    app.navigate_workspace_history(source, HistoryDirection::Redo)
        .unwrap();
    assert!(app.workspace.scenes[1].render.camera.is_some());
    assert!(
        app.workspace.scenes[1]
            .document
            .scene
            .as_ref()
            .unwrap()
            .meshes()
            .iter()
            .any(|layer| layer.id() == layer_id)
    );
}

#[test]
fn undo_commits_while_pointer_button_is_fenced() {
    let (mut app, source, layer_id, _) = app_with_layer();
    let destination = move_to_new_scene(&mut app, source, layer_id);
    let target = scene(&app, destination).target();
    app.workspace
        .input
        .begin_camera_gesture(target, GestureKind::CameraOrbit);
    let _ = app.workspace.input.escape(PointerButtons {
        primary: true,
        ..PointerButtons::default()
    });
    app.workspace.scenes[0]
        .render
        .invalidation
        .consume_live_scene();

    app.navigate_workspace_history(destination, HistoryDirection::Undo)
        .unwrap();
    assert_eq!(app.workspace.scenes.len(), 1);
    assert_eq!(
        app.workspace.layout,
        WorkspaceLayout::single(app.workspace.scenes[0].pane),
        "the restored single layout stays on the surviving pane while activation defers"
    );
    assert!(
        !app.ensure_single_layout_matches_active(),
        "a fenced stale active pane must not retarget the visible pane"
    );
    assert_eq!(
        app.workspace.layout,
        WorkspaceLayout::single(app.workspace.scenes[0].pane)
    );
    assert!(
        app.workspace.scenes[0]
            .render
            .invalidation
            .live_scene_stale()
    );
}
