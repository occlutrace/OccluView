//! Transfer layer-state tests: layer opacity, tints, and destination state.

#![allow(
    clippy::float_cmp,
    reason = "Layer-state tests compare exact opacity and tint floats."
)]

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;

use occluview_core::{Mesh, Scene, SceneMesh, SceneMeshId};

use crate::app::OccluViewApp;
use crate::app::workspace::commands::{LayerIds, SplitSide, TransferDestination};
use crate::app::workspace::history::HistoryDirection;

use super::{app_with_layer, reserved_destination};

#[test]
fn save_after_transfer_keeps_layer_state_through_undo_redo() {
    let (mut app, source, layer_id, mesh) = app_with_layer();
    let (reserved_key, pane) = reserved_destination(&mut app);
    let source_document = &mut app.workspace.scenes[0].document;
    source_document.current_paths = vec![PathBuf::from("source-scan.stl")];
    source_document.unsaved_edit_layer_ids.insert(layer_id);
    source_document.hidden_layer_stack.push(layer_id);
    source_document
        .translucent_layer_restore
        .insert(layer_id, 0.35);
    // A popup open at frame start does not block the transfer.
    app.ui.popup_open_at_frame_start = true;

    app.transfer_layers(
        source,
        TransferDestination::CreateBeside {
            scene: reserved_key,
            pane,
            side: SplitSide::Right,
        },
        LayerIds::one(layer_id),
    )
    .unwrap();

    assert_eq!(app.workspace.scenes.len(), 2);
    assert_eq!(app.workspace.scenes[1].key, reserved_key);
    assert_moved_layer_state(&app, layer_id, &mesh);

    let moved_document = &mut app.workspace.scenes[1].document;
    moved_document.unsaved_edit_layer_ids.remove(&layer_id);
    moved_document.hidden_layer_stack.clear();
    moved_document
        .translucent_layer_restore
        .insert(layer_id, 0.8);
    let moved_layer = moved_document
        .live_scene_mut()
        .unwrap()
        .meshes_mut()
        .first_mut()
        .unwrap();
    moved_layer.visible = false;
    moved_layer.opacity = 0.45;

    app.navigate_workspace_history(reserved_key, HistoryDirection::Undo)
        .unwrap();
    assert_eq!(app.workspace.scenes.len(), 1);
    assert_restored_layer_state(&app, layer_id, &mesh);

    let restored_document = &mut app.workspace.scenes[0].document;
    restored_document.current_paths = vec![PathBuf::from("changed-after-undo.stl")];
    restored_document.unsaved_edit_layer_ids.remove(&layer_id);
    restored_document.hidden_layer_stack.clear();
    restored_document
        .translucent_layer_restore
        .insert(layer_id, 0.9);
    let restored_layer = restored_document
        .live_scene_mut()
        .unwrap()
        .meshes_mut()
        .first_mut()
        .unwrap();
    restored_layer.visible = true;
    restored_layer.opacity = 0.65;

    app.navigate_workspace_history(source, HistoryDirection::Redo)
        .unwrap();
    assert_eq!(app.workspace.scenes.len(), 2);
    let recreated = app.workspace.scenes[1].key;
    assert_eq!(recreated.id, reserved_key.id);
    assert_ne!(recreated.epoch, reserved_key.epoch);
    assert_redone_layer_state(&app, layer_id, &mesh);
}

fn assert_moved_layer_state(app: &OccluViewApp, layer_id: SceneMeshId, mesh: &Arc<Mesh>) {
    let moved = app.workspace.scenes[1]
        .document
        .scene
        .as_ref()
        .unwrap()
        .meshes()[0]
        .clone();
    assert_eq!(moved.id(), layer_id);
    assert!(Arc::ptr_eq(&moved.mesh, mesh));
    assert_eq!(
        app.workspace.scenes[1].document.current_paths,
        [PathBuf::from("source-scan.stl")]
    );
    assert!(
        app.workspace.scenes[1]
            .document
            .unsaved_edit_layer_ids
            .contains(&layer_id)
    );
    assert_eq!(
        app.workspace.scenes[1].document.hidden_layer_stack,
        [layer_id]
    );
    assert_eq!(
        app.workspace.scenes[1]
            .document
            .translucent_layer_restore
            .get(&layer_id),
        Some(&0.35)
    );
}

fn assert_restored_layer_state(app: &OccluViewApp, layer_id: SceneMeshId, mesh: &Arc<Mesh>) {
    let restored = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .unwrap()
        .meshes()[0]
        .clone();
    assert_eq!(restored.id(), layer_id);
    assert!(Arc::ptr_eq(&restored.mesh, mesh));
    assert_eq!(
        app.workspace.scenes[0].document.current_paths,
        [PathBuf::from("source-scan.stl")]
    );
    assert!(
        !app.workspace.scenes[0]
            .document
            .unsaved_edit_layer_ids
            .contains(&layer_id)
    );
    assert!(
        app.workspace.scenes[0]
            .document
            .hidden_layer_stack
            .is_empty()
    );
    assert_eq!(
        app.workspace.scenes[0]
            .document
            .translucent_layer_restore
            .get(&layer_id),
        Some(&0.8)
    );
    assert!(!restored.visible);
    assert_eq!(restored.opacity, 0.45);
}

fn assert_redone_layer_state(app: &OccluViewApp, layer_id: SceneMeshId, mesh: &Arc<Mesh>) {
    let redone = app.workspace.scenes[1]
        .document
        .scene
        .as_ref()
        .unwrap()
        .meshes()[0]
        .clone();
    assert_eq!(redone.id(), layer_id);
    assert!(Arc::ptr_eq(&redone.mesh, mesh));
    assert_eq!(
        app.workspace.scenes[1].document.current_paths,
        [PathBuf::from("changed-after-undo.stl")]
    );
    assert!(
        !app.workspace.scenes[1]
            .document
            .unsaved_edit_layer_ids
            .contains(&layer_id)
    );
    assert!(
        app.workspace.scenes[1]
            .document
            .hidden_layer_stack
            .is_empty()
    );
    assert_eq!(
        app.workspace.scenes[1]
            .document
            .translucent_layer_restore
            .get(&layer_id),
        Some(&0.9)
    );
    assert!(redone.visible);
    assert_eq!(redone.opacity, 0.65);
}

#[test]
fn undo_restores_hidden_stack_order_for_several_layers() {
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let source = app.workspace.scenes[0].key;
    let mut scene = Scene::new();
    let mut ids = Vec::new();
    for _ in 0..3 {
        let layer = SceneMesh::new(Arc::new(Mesh::empty()));
        ids.push(layer.id());
        scene.add(layer);
    }
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    app.workspace.scenes[0].document.hidden_layer_stack = vec![ids[2], ids[1], ids[0]];
    let (destination, pane) = reserved_destination(&mut app);

    app.transfer_layers(
        source,
        TransferDestination::CreateBeside {
            scene: destination,
            pane,
            side: SplitSide::Right,
        },
        LayerIds::many(vec![ids[0], ids[1], ids[2]]),
    )
    .unwrap();

    app.navigate_workspace_history(destination, HistoryDirection::Undo)
        .unwrap();

    assert_eq!(
        app.workspace.scenes[0].document.hidden_layer_stack,
        [ids[2], ids[1], ids[0]]
    );
}

#[test]
fn transfer_preserves_hidden_stack_order_in_destination() {
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let source = app.workspace.scenes[0].key;
    let mut scene = Scene::new();
    let mut ids = Vec::new();
    for _ in 0..3 {
        let layer = SceneMesh::new(Arc::new(Mesh::empty()));
        ids.push(layer.id());
        scene.add(layer);
    }
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    let hidden_order = vec![ids[2], ids[1], ids[0]];
    app.workspace.scenes[0].document.hidden_layer_stack = hidden_order.clone();
    let (destination, pane) = reserved_destination(&mut app);

    app.transfer_layers(
        source,
        TransferDestination::CreateBeside {
            scene: destination,
            pane,
            side: SplitSide::Right,
        },
        LayerIds::many(ids),
    )
    .unwrap();

    assert_eq!(
        app.workspace.scenes[1].document.hidden_layer_stack,
        hidden_order
    );
}
