use std::sync::Arc;

use occluview_core::{Mesh, Scene, SceneMesh, SceneMeshId};

use crate::app::workspace::history::HistoryStepKind;

use super::super::state::{BusyFinish, EditModeCommand, EditSessionToken, LayerKey};
use super::super::EditModeController;
use super::snapshot::{
    scene_layer_ids, scene_mesh_snapshot_bytes_from_mesh, scene_snapshot_bytes,
    MeshEditUndoSnapshot,
};

impl EditModeController {
    /// Start a busy layer edit and stage the layer snapshot; `None` while busy.
    pub(crate) fn begin_layer_edit(
        &mut self,
        layer: &SceneMesh,
        command: EditModeCommand,
    ) -> Option<EditSessionToken> {
        self.begin_layer_edit_with_snapshot(layer, layer.mesh.clone(), command)
    }

    /// Begin a layer edit from a prebuilt mesh snapshot. The mesh is shared, not copied.
    pub(crate) fn begin_layer_edit_with_snapshot(
        &mut self,
        layer: &SceneMesh,
        snapshot_mesh: Arc<Mesh>,
        command: EditModeCommand,
    ) -> Option<EditSessionToken> {
        let token = self.begin_session(LayerKey::from_scene_mesh_id(layer.id()), command)?;
        let snapshot_bytes = scene_mesh_snapshot_bytes_from_mesh(&snapshot_mesh);
        self.store_pending_snapshot(
            HistoryStepKind::LayerEdit {
                layer_id: layer.id(),
            },
            MeshEditUndoSnapshot::Layer(layer.with_mesh(snapshot_mesh)),
            snapshot_bytes,
        );
        Some(token)
    }

    /// Start a busy whole-scene edit and stage the current scene and layer-id guard; `None` while busy.
    pub(crate) fn begin_scene_edit(
        &mut self,
        scene: &Scene,
        layer_id: SceneMeshId,
        command: EditModeCommand,
    ) -> Option<EditSessionToken> {
        let token = self.begin_session(LayerKey::from_scene_mesh_id(layer_id), command)?;
        self.store_pending_snapshot(
            HistoryStepKind::SceneEdit { layer_id },
            MeshEditUndoSnapshot::Scene {
                scene: scene.clone(),
                // Pre-op id-set; success overwrites it with the post-op set.
                guard_ids: scene_layer_ids(scene),
            },
            scene_snapshot_bytes(scene),
        );
        Some(token)
    }

    /// Commit the pending snapshot for `token` and mark the session dirty; a stale or idle token changes nothing.
    pub(crate) fn finish_layer_edit_success(&mut self, token: EditSessionToken) -> BusyFinish {
        let finish = self.state.finish_busy_success(token, true);
        if finish != BusyFinish::Applied {
            return finish;
        }
        // Commit the pre-op snapshot and drop the displaced redo history.
        self.commit_applied_edit();
        finish
    }

    /// Finish a structural op that changed the scene, stamping the post-op id-set.
    pub(crate) fn finish_scene_edit_success(
        &mut self,
        token: EditSessionToken,
        post_op_scene: &Scene,
    ) -> BusyFinish {
        let finish = self.state.finish_busy_success(token, true);
        if finish != BusyFinish::Applied {
            return finish;
        }
        if self.last_snapshot_stored {
            let post_op_ids = scene_layer_ids(post_op_scene);
            if let Some(command_id) = self.pending_history_command {
                self.history
                    .borrow_mut()
                    .update_pending::<MeshEditUndoSnapshot>(command_id, |snapshot| {
                        if let MeshEditUndoSnapshot::Scene { guard_ids, .. } = snapshot {
                            *guard_ids = post_op_ids;
                        }
                    });
            }
        }
        self.commit_applied_edit();
        finish
    }

    /// Discard the pending snapshot and record the error for `token`; a stale or idle token changes nothing.
    pub(crate) fn finish_edit_error(
        &mut self,
        token: EditSessionToken,
        message: String,
    ) -> BusyFinish {
        let finish = self.state.finish_busy_error(token, message);
        if finish != BusyFinish::Applied {
            return finish;
        }
        self.discard_pending_snapshot();
        finish
    }

    /// Finish a busy op that changed nothing, discarding the pre-op snapshot.
    pub(crate) fn finish_edit_noop(&mut self, token: EditSessionToken) -> BusyFinish {
        let finish = self.state.finish_busy_success(token, false);
        if finish == BusyFinish::Applied {
            self.discard_pending_snapshot();
        }
        finish
    }

    fn begin_session(
        &mut self,
        layer_key: LayerKey,
        command: EditModeCommand,
    ) -> Option<EditSessionToken> {
        if !self.state.begin_clean(layer_key) {
            return None;
        }
        let token = self.next_session_token();
        if !self.state.begin_busy(command, token) {
            return None;
        }
        Some(token)
    }

    fn commit_pending_snapshot(&mut self) {
        self.last_snapshot_stored = self
            .pending_history_command
            .take()
            .is_some_and(|id| self.history.borrow_mut().commit_pending_edit(id));
    }

    fn store_pending_snapshot(
        &mut self,
        kind: HistoryStepKind,
        snapshot: MeshEditUndoSnapshot,
        bytes: usize,
    ) {
        self.last_snapshot_stored = false;
        self.pending_history_command = self
            .history
            .borrow_mut()
            .push_pending_edit(self.history_scope, kind, snapshot, bytes);
        self.last_snapshot_stored = self.pending_history_command.is_some();
    }

    fn commit_applied_edit(&mut self) {
        self.commit_pending_snapshot();
        self.session_dirty = true;
    }

    fn discard_pending_snapshot(&mut self) {
        if let Some(command_id) = self.pending_history_command.take() {
            self.history.borrow_mut().discard_pending(command_id);
        }
        self.last_snapshot_stored = false;
    }
}
