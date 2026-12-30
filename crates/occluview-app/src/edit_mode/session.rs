//! Edit-session lifecycle: entry, finish, cancel, dirty, busy, reset.

use occluview_core::{Scene, SceneMesh};

use super::face_selection::is_selectable;
use super::gesture::SelectGesture;
use super::state::{EditModeState, LayerKey};
use super::undo::checkpoint_bytes;
use super::{EditModeController, EditSessionStartFailure};

impl EditModeController {
    /// Enters face selection on `layer`, storing the Cancel baseline on first entry;
    /// false when unavailable.
    pub(crate) fn begin_face_selection(&mut self, layer: &SceneMesh, scene: &Scene) -> bool {
        self.session_start_failure = None;
        if self.is_busy() || !is_selectable(layer) {
            return false;
        }
        if self.selections.ensure_for_entry(layer).is_none() {
            return false;
        }
        let starting_session = self.edit_checkpoint.is_none();
        self.active_layer_id = Some(layer.id());
        // State was checked idle above; begin_clean cannot report busy here.
        let _ = self
            .state
            .begin_clean(LayerKey::from_scene_mesh_id(layer.id()));

        if starting_session {
            let checkpoint = self.history.borrow_mut().begin_edit_checkpoint(
                self.history_scope,
                scene.clone(),
                checkpoint_bytes(scene),
            );
            let Some(checkpoint) = checkpoint else {
                self.session_start_failure =
                    Some(EditSessionStartFailure::HistoryCapacityUnavailable);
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

    /// Closes the session, keeping edits and dropping checkpoint, marks and gesture.
    pub(crate) fn finish_edit_session(&mut self) {
        self.reset_session_members();
        if let Some(checkpoint_id) = self.edit_checkpoint.take() {
            self.history
                .borrow_mut()
                .finish_edit_checkpoint(checkpoint_id);
        }
    }

    /// Reverts the session and returns the entry baseline; `None` when none is open.
    pub(crate) fn cancel_edit_session(&mut self) -> Option<Scene> {
        let checkpoint_id = self.edit_checkpoint.take()?;
        let baseline = self
            .history
            .borrow_mut()
            .cancel_edit_checkpoint(checkpoint_id);
        self.reset_session_members();
        if let Some(command_id) = self.pending_history_command.take() {
            self.history.borrow_mut().discard_pending(command_id);
        }
        self.last_snapshot_stored = false;
        baseline
    }

    /// Bytes the shared workspace history holds.
    pub(crate) fn history_bytes(&self) -> usize {
        self.history.borrow().used_bytes()
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.session_dirty || self.state.is_dirty()
    }

    pub(crate) fn is_busy(&self) -> bool {
        matches!(self.state, EditModeState::Busy { .. })
    }

    pub(crate) fn clear(&mut self) {
        self.reset_session_members();
        if let Some(checkpoint_id) = self.edit_checkpoint.take() {
            self.history
                .borrow_mut()
                .finish_edit_checkpoint(checkpoint_id);
        }
        if let Some(command_id) = self.pending_history_command.take() {
            self.history.borrow_mut().discard_pending(command_id);
        }
        self.history.borrow_mut().clear_scope(self.history_scope);
        self.last_snapshot_stored = false;
        self.session_start_failure = None;
    }

    fn reset_session_members(&mut self) {
        self.selections.clear_all();
        self.active_layer_id = None;
        self.session_layer_id = None;
        self.session_dirty = false;
        self.gesture = SelectGesture::default();
        self.state.reset_inactive();
    }
}
