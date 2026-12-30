//! Shared layer transfer test fixtures and declarations for transfer test modules.

#![allow(
    clippy::unwrap_used,
    reason = "Transfer tests unwrap prepared fixture scenes and records."
)]

use std::sync::Arc;

use eframe::egui;

use occluview_core::{Mesh, Scene, SceneMesh, SceneMeshId};

use crate::app::OccluViewApp;
use crate::app::workspace::commands::{LayerIds, SplitSide, TransferDestination};
use crate::app::workspace::history::{HistoryDirection, HistoryStepKind};
use crate::app::workspace::id::{PaneId, SceneKey};
use crate::app::workspace::state::SceneSession;

mod align_overlay;
mod resync_order;

mod history;

mod layer_state;

mod preflight;

mod ruler_overlay;

fn app_with_layer() -> (OccluViewApp, SceneKey, SceneMeshId, Arc<Mesh>) {
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let source_key = app.workspace.scenes[0].key;
    let mesh = Arc::new(Mesh::empty());
    let layer = SceneMesh::new(Arc::clone(&mesh));
    let layer_id = layer.id();
    let mut scene = Scene::new();
    scene.add(layer);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    (app, source_key, layer_id, mesh)
}

fn reserved_destination(app: &mut OccluViewApp) -> (SceneKey, PaneId) {
    (
        app.workspace.ids.allocate_scene().unwrap(),
        app.workspace.ids.allocate_pane_id().unwrap(),
    )
}

fn move_to_new_scene(app: &mut OccluViewApp, source: SceneKey, layer: SceneMeshId) -> SceneKey {
    let (destination, pane) = reserved_destination(app);
    app.transfer_layers(
        source,
        TransferDestination::CreateBeside {
            scene: destination,
            pane,
            side: SplitSide::Right,
        },
        LayerIds::one(layer),
    )
    .unwrap();
    destination
}

fn scene(app: &OccluViewApp, key: SceneKey) -> &SceneSession {
    app.workspace
        .scenes
        .iter()
        .find(|scene| scene.key == key)
        .unwrap()
}

fn scene_mut(app: &mut OccluViewApp, key: SceneKey) -> &mut SceneSession {
    app.workspace
        .scenes
        .iter_mut()
        .find(|scene| scene.key == key)
        .unwrap()
}

fn top_step_kind(
    app: &OccluViewApp,
    scene: SceneKey,
    direction: HistoryDirection,
) -> HistoryStepKind {
    app.workspace
        .history
        .borrow()
        .top_step(Some(scene), direction)
        .unwrap()
        .kind
}
