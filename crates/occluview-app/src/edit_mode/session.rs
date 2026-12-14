//! Edit-session lifecycle: entry, finish, cancel, dirty and busy state, full reset.
//!
//! The first face selection of a session stores the Cancel baseline in the shared
//! history. Finish keeps the edit steps for undo; Cancel restores the baseline.

use occluview_core::{Scene, SceneMesh};

use super::checkpoint_bytes;
use super::gesture::SelectGesture;
use super::state::{EditModeState, LayerKey};
use super::{EditModeController, EditSessionStartFailure};

impl EditModeController {
    /// Enter face selection on `layer`, storing the Cancel baseline on the first entry.
    /// Returns false for a hidden, point-cloud or empty layer, while an edit is busy,
    /// or when the shared history cannot hold the baseline.
    pub(crate) fn begin_face_selection(&mut self, layer: &SceneMesh, scene: &Scene) -> bool {
        self.session_start_failure = None;
        if matches!(self.state, EditModeState::Busy { .. })
            || !layer.visible
            || layer.mesh.is_point_cloud()
            || layer.mesh.triangle_count() == 0
        {
            return false;
        }
        if self.selections.ensure_for_entry(layer).is_none() {
            return false;
        }
        let starting_session = self.edit_checkpoint.is_none();
        self.active_layer_id = Some(layer.id());
        let _ = self.state.begin_clean(LayerKey::from_scene_mesh_id(layer.id()));

        // Capture the pre-edit scene once per session so Cancel reverts every edit.
        if starting_session {
            let checkpoint = self.history.borrow_mut().begin_edit_checkpoint(
                self.history_scope,
                scene.clone(),
                checkpoint_bytes(scene),
            );
            let Some(checkpoint) = checkpoint else {
                self.session_start_failure =
                    Some(EditSessionStartFailure::HistoryCapacityUnavailable);
                self.selections.clear_all();
                self.active_layer_id = None;
                self.session_layer_id = None;
                self.state.reset_inactive();
                return false;
            };
            self.edit_checkpoint = Some(checkpoint);
            self.session_dirty = false;
            self.gesture = SelectGesture::Lasso;
            self.through_mesh = true;
        }
        self.session_layer_id = Some(layer.id());
        true
    }

    /// Close the session (Done); edits are already live.
    pub(crate) fn finish_edit_session(&mut self) {
        self.selections.clear_all();
        self.active_layer_id = None;
        if let Some(checkpoint_id) = self.edit_checkpoint.take() {
            self.history
                .borrow_mut()
                .finish_edit_checkpoint(checkpoint_id);
        }
        self.session_dirty = false;
        self.session_layer_id = None;
        self.gesture = SelectGesture::default();
        self.state.reset_inactive();
    }

    /// Revert the whole session (Cancel) and return its baseline scene when the
    /// history still stores it. `None` when no session is open or the checkpoint is
    /// gone; in both cases the session is closed.
    pub(crate) fn cancel_edit_session(&mut self) -> Option<Scene> {
        let checkpoint_id = self.edit_checkpoint.take()?;
        let baseline = self
            .history
            .borrow_mut()
            .cancel_edit_checkpoint(checkpoint_id);
        self.selections.clear_all();
        self.active_layer_id = None;
        self.session_layer_id = None;
        self.session_dirty = false;
        if let Some(command_id) = self.pending_history_command.take() {
            self.history.borrow_mut().discard_pending(command_id);
        }
        self.last_snapshot_stored = false;
        self.gesture = SelectGesture::default();
        self.state.reset_inactive();
        baseline
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.session_dirty || self.state.is_dirty()
    }

    pub(crate) fn is_busy(&self) -> bool {
        matches!(self.state, EditModeState::Busy { .. })
    }

    /// End the session without reverting the scene and drop its history scope.
    pub(crate) fn clear(&mut self) {
        self.state.reset_inactive();
        if let Some(checkpoint_id) = self.edit_checkpoint.take() {
            self.history
                .borrow_mut()
                .finish_edit_checkpoint(checkpoint_id);
        }
        if let Some(command_id) = self.pending_history_command.take() {
            self.history.borrow_mut().discard_pending(command_id);
        }
        self.history.borrow_mut().clear_scope(self.history_scope);
        self.selections.clear_all();
        self.active_layer_id = None;
        self.gesture = SelectGesture::default();
        self.session_dirty = false;
        self.session_layer_id = None;
        self.last_snapshot_stored = false;
        self.session_start_failure = None;
    }
}
