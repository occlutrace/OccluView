//! Edit-mode layer and scene edit start, commit and error completion operations.

use std::sync::Arc;

use occluview_core::{Mesh, MeshDelta, Scene, SceneMesh, SceneMeshId};

use crate::app::workspace::history::HistoryStepKind;

use super::super::EditModeController;
use super::super::state::{BusyFinish, EditModeCommand, EditSessionToken, LayerKey};
use super::snapshot::{
    MeshEditUndoSnapshot, scene_layer_ids, scene_mesh_snapshot_bytes_from_mesh,
    scene_snapshot_bytes,
};

impl EditModeController {
    /// Start a busy layer edit and stage the layer snapshot; `None` while busy.
    pub(crate) fn begin_layer_edit(
        &mut self,
        layer: &SceneMesh,
        command: EditModeCommand,
    ) -> Option<EditSessionToken> {
        let token = self.begin_session(LayerKey::from_scene_mesh_id(layer.id()), command)?;
        let snapshot_bytes = scene_mesh_snapshot_bytes_from_mesh(&layer.mesh);
        self.store_pending_snapshot(
            HistoryStepKind::LayerEdit {
                layer_id: layer.id(),
            },
            MeshEditUndoSnapshot::Layer(layer.with_mesh(layer.mesh.clone())),
            snapshot_bytes,
        );
        Some(token)
    }

    /// Start a sculpt stroke's edit. `undo` applies to the sculpted mesh the layer is about to
    /// take and restores the one before the stroke.
    pub(crate) fn begin_sculpt_edit(
        &mut self,
        layer: &SceneMesh,
        undo: MeshDelta,
        command: EditModeCommand,
    ) -> Option<EditSessionToken> {
        let token = self.begin_session(LayerKey::from_scene_mesh_id(layer.id()), command)?;
        let bytes = undo.bytes();
        self.store_pending_snapshot(
            HistoryStepKind::LayerEdit {
                layer_id: layer.id(),
            },
            MeshEditUndoSnapshot::LayerDelta {
                shell: layer.with_mesh(Arc::new(Mesh::empty())),
                delta: Box::new(undo),
            },
            bytes,
        );
        Some(token)
    }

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

    /// Commit `token`'s pending snapshot and mark the session dirty; ignore stale or idle tokens.
    pub(crate) fn finish_layer_edit_success(&mut self, token: EditSessionToken) -> BusyFinish {
        let finish = self.state.finish_busy_success(token, true);
        if finish != BusyFinish::Applied {
            return finish;
        }
        self.commit_applied_edit();
        finish
    }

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
        self.pending_history_command =
            self.history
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

    /// Whether the pending pre-operation snapshot fits the history byte budget.
    pub(crate) fn pending_snapshot_fits_budget(&self) -> bool {
        let Some(command_id) = self.pending_history_command else {
            return false;
        };
        self.history.borrow().pending_fits_byte_budget(command_id)
    }
}
