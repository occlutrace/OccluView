//! Transfer ruler overlay tests: derived overlay drops and removed scene rulers.

use std::sync::Arc;

use glam::Vec3;

use occluview_core::{Mesh, OverlayKind, Scene, SceneMesh, SceneMeshId};

use crate::app::workspace::commands::{LayerIds, TransferDestination};
use crate::app::workspace::history::HistoryDirection;
use crate::app::workspace::layout::WorkspaceLayout;
use crate::app::workspace::state::SceneSession;

use super::{app_with_layer, reserved_destination};

#[test]
fn transfer_drops_derived_layer_overlay_and_clears_only_removed_scene_rulers() {
    let (mut app, source, layer_id, _) = app_with_layer();
    let colors = Arc::new(Vec::new());
    let analyzed_layer = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .unwrap()
        .meshes()[0]
        .clone()
        .with_overlay(OverlayKind::Measured, Some(colors));
    let mut source_scene = Scene::new();
    source_scene.add(analyzed_layer);
    app.workspace.scenes[0].document.scene = Some(Arc::new(source_scene));
    app.workspace.scenes[0]
        .tools
        .measure
        .place_ruler_point(Vec3::ZERO);
    app.workspace.scenes[0]
        .tools
        .measure
        .place_ruler_point(Vec3::X);

    let (destination, pane) = reserved_destination(&mut app);
    let mut destination_session = SceneSession::new(
        destination,
        pane,
        "Destination".to_owned(),
        None,
        &app.workspace.history,
    );
    let mut destination_scene = Scene::new();
    destination_scene.add(SceneMesh::new(Mesh::empty()));
    destination_session.document.scene = Some(Arc::new(destination_scene));
    destination_session
        .tools
        .measure
        .place_ruler_point(Vec3::ZERO);
    destination_session.tools.measure.place_ruler_point(Vec3::Y);
    app.workspace.scenes.push(destination_session);
    app.workspace.layout = WorkspaceLayout::SideBySide {
        left: app.workspace.scenes[0].pane,
        right: pane,
        ratio: 0.5,
    };

    // A popup open at frame start does not block the transfer.
    app.ui.popup_open_at_frame_start = true;
    app.transfer_layers(
        source,
        TransferDestination::Existing(destination),
        LayerIds::one(layer_id),
    )
    .unwrap();
    assert_eq!(app.workspace.scenes[0].tools.measure.ruler_count(), 0);
    assert_eq!(app.workspace.scenes[1].tools.measure.ruler_count(), 1);
    assert_transferred_layer_has_no_overlay(&app, 1, layer_id);

    app.workspace.scenes[0]
        .tools
        .measure
        .place_ruler_point(Vec3::ZERO);
    app.workspace.scenes[0]
        .tools
        .measure
        .place_ruler_point(Vec3::Z);
    app.navigate_workspace_history(destination, HistoryDirection::Undo)
        .unwrap();
    assert_eq!(app.workspace.scenes[0].tools.measure.ruler_count(), 1);
    assert_eq!(app.workspace.scenes[1].tools.measure.ruler_count(), 0);
    assert_transferred_layer_has_no_overlay(&app, 0, layer_id);
}

fn assert_transferred_layer_has_no_overlay(
    app: &crate::app::OccluViewApp,
    scene_index: usize,
    layer_id: SceneMeshId,
) {
    let transferred = app.workspace.scenes[scene_index]
        .document
        .scene
        .as_ref()
        .unwrap()
        .meshes()
        .iter()
        .find(|layer| layer.id() == layer_id)
        .unwrap();
    assert_eq!(transferred.overlay_kind(), None);
}
