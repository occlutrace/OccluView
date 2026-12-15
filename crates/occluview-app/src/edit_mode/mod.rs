mod gesture;

mod scene_sync;

mod face_selection;

mod screen_polygon;

mod selection_commands;

mod face_selection_set;

mod session;

mod state;

mod undo;

#[cfg(test)]
mod controller_tests;

#[cfg(test)]
mod multi_layer_selection_tests;

#[cfg(test)]
mod scene_sync_tests;

#[cfg(test)]
mod session_multi_layer_tests;

#[cfg(test)]
mod session_tests;

#[cfg(test)]
mod state_tests;

#[cfg(test)]
mod test_accessors;

#[cfg(test)]
mod test_fixtures;

use occluview_core::SceneMeshId;

use crate::app::workspace::history::{
    DEFAULT_HISTORY_BYTES, DEFAULT_HISTORY_COUNT, EditCheckpointId, HistoryCommandId,
    HistoryDirection, HistoryStepInfo, WorkspaceHistory, WorkspaceHistoryHandle,
};
use crate::app::workspace::id::SceneKey;

pub(crate) use face_selection::ScreenPolygonSelectionRequest;
use face_selection_set::FaceSelectionSet;
use gesture::SelectGesture;
use state::EditModeState;
pub(crate) use state::{BusyFinish, EditModeCommand, EditSessionToken};
#[cfg(test)]
pub(in crate::edit_mode) use state::LayerKey;
pub(in crate::edit_mode) use undo::checkpoint_bytes;
pub(crate) use undo::{MeshEditUndoSnapshot, StructuralHistoryStep};

/// Why begin_face_selection could not open an edit session.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum EditSessionStartFailure {
    /// The shared history could not retain the baseline required by Cancel.
    HistoryCapacityUnavailable,
}

/// Edit-mode state for one document: per-layer face marks, the session and busy
/// state machine, and the scene-scoped undo journal.
pub(crate) struct EditModeController {
    state: EditModeState,
    history: WorkspaceHistoryHandle,
    history_scope: Option<SceneKey>,
    selections: FaceSelectionSet,
    active_layer_id: Option<SceneMeshId>,
    next_token: u64,
    gesture: SelectGesture,
    through_mesh: bool,
    edit_checkpoint: Option<EditCheckpointId>,
    session_dirty: bool,
    session_layer_id: Option<SceneMeshId>,
    last_snapshot_stored: bool,
    pending_history_command: Option<HistoryCommandId>,
    session_start_failure: Option<EditSessionStartFailure>,
}

impl Default for EditModeController {
    fn default() -> Self {
        Self::new(DEFAULT_HISTORY_COUNT, DEFAULT_HISTORY_BYTES)
    }
}

impl EditModeController {
    /// Controller over a new journal with the given step and byte limits, scoped to no scene.
    pub(crate) fn new(max_undo_count: usize, max_undo_bytes: usize) -> Self {
        Self::new_with_history(
            WorkspaceHistory::shared(max_undo_count, max_undo_bytes),
            None,
        )
    }

    /// Controller over a journal shared with the workspace, recording steps under
    /// `scene_key` and keeping the journal's limits at or below `max_undo_count`
    /// steps and `max_undo_bytes` bytes.
    pub(crate) fn new_for_scene(
        history: WorkspaceHistoryHandle,
        scene_key: SceneKey,
        max_undo_count: usize,
        max_undo_bytes: usize,
    ) -> Self {
        history
            .borrow_mut()
            .constrain_limits(max_undo_count, max_undo_bytes);
        Self::new_with_history(history, Some(scene_key))
    }

    fn new_with_history(history: WorkspaceHistoryHandle, history_scope: Option<SceneKey>) -> Self {
        Self {
            state: EditModeState::default(),
            history,
            history_scope,
            selections: FaceSelectionSet::default(),
            active_layer_id: None,
            next_token: 1,
            gesture: SelectGesture::default(),
            through_mesh: false,
            edit_checkpoint: None,
            session_dirty: false,
            session_layer_id: None,
            last_snapshot_stored: false,
            pending_history_command: None,
            session_start_failure: None,
        }
    }

    fn next_session_token(&mut self) -> EditSessionToken {
        let token = EditSessionToken::new(self.next_token);
        self.next_token = self.next_token.checked_add(1).unwrap_or(1);
        token
    }

    /// Whether lasso capture is armed rather than marquee.
    pub(crate) fn lasso_armed(&self) -> bool {
        matches!(self.gesture, SelectGesture::Lasso)
    }

    /// Whether a click selects a connected component rather than one face.
    pub(crate) fn object_mode(&self) -> bool {
        matches!(self.gesture, SelectGesture::Object)
    }

    /// Arm or disarm lasso capture; disarming returns to marquee. True when the gesture changed.
    pub(crate) fn set_lasso_armed(&mut self, armed: bool) -> bool {
        self.set_gesture(if armed {
            SelectGesture::Lasso
        } else {
            SelectGesture::Marquee
        })
    }

    /// Arm or disarm object mode; disarming returns to marquee. True when the gesture changed.
    pub(crate) fn set_object_mode(&mut self, active: bool) -> bool {
        self.set_gesture(if active {
            SelectGesture::Object
        } else {
            SelectGesture::Marquee
        })
    }

    fn set_gesture(&mut self, next: SelectGesture) -> bool {
        if self.gesture == next {
            return false;
        }
        self.gesture = next;
        true
    }

    /// Whether region selection includes back-facing and degenerate triangles.
    pub(crate) fn through_mesh(&self) -> bool {
        self.through_mesh
    }

    /// Layer of the open edit session, or None when no session is open.
    pub(crate) fn session_layer_id(&self) -> Option<SceneMeshId> {
        self.session_layer_id
    }

    /// Whether an edit session is open with its Cancel baseline stored.
    pub(crate) fn has_active_session(&self) -> bool {
        self.edit_checkpoint.is_some()
    }

    /// The failure recorded by the last `begin_face_selection`, consumed on read.
    pub(crate) fn take_session_start_failure(&mut self) -> Option<EditSessionStartFailure> {
        self.session_start_failure.take()
    }

    /// Toggle the surface/through-mesh mode. Returns true when changed.
    pub(crate) fn set_through_mesh(&mut self, through_mesh: bool) -> bool {
        if self.through_mesh == through_mesh {
            return false;
        }
        self.through_mesh = through_mesh;
        true
    }

    /// Top Undo or Redo step in this controller's history scope.
    pub(crate) fn next_history_step(&self, direction: HistoryDirection) -> Option<HistoryStepInfo> {
        self.history
            .borrow()
            .top_step(self.history_scope, direction)
    }

    /// Start a new scene lifetime under `new_key`; the session and the previous
    /// scope's steps are dropped.
    pub(crate) fn rebind_scene_scope(&mut self, new_key: SceneKey) {
        self.clear();
        self.history_scope = Some(new_key);
    }
}
