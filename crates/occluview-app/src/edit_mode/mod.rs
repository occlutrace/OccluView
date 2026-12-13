#[cfg(test)]
mod multi_layer_selection_tests;
#[cfg(test)]
mod controller_tests;
mod gesture;
mod scene_sync;
#[cfg(test)]
mod scene_sync_tests;
mod selection;
mod selection_geometry;
mod selection_ops;
mod selection_set;
mod session;
#[cfg(test)]
mod session_multi_layer_tests;
#[cfg(test)]
mod session_tests;
pub(crate) mod state;
#[cfg(test)]
mod state_tests;
mod undo;
pub(crate) mod undo_snapshot;

use crate::app::workspace::history::{
    EditCheckpointId, HistoryCommandId, HistoryDirection, HistoryStepInfo, WorkspaceHistory,
    WorkspaceHistoryHandle,
};
use crate::app::workspace::id::SceneKey;
use occluview_core::SceneMeshId;
pub(crate) use selection::ScreenPolygonSelectionRequest;
use selection_set::FaceSelectionSet;
pub(crate) use gesture::SelectGesture;
pub(crate) use state::{EditModeCommand, EditModeState, EditSessionToken};
// History/session enums are consumed by tests across modules only.
#[cfg(test)]
pub(crate) use state::{BusyFinish, LayerKey};
pub(crate) use undo_snapshot::StructuralHistoryStep;

const DEFAULT_UNDO_COUNT: usize = crate::app::workspace::history::DEFAULT_HISTORY_COUNT;
const DEFAULT_UNDO_BYTES: usize = crate::app::workspace::history::DEFAULT_HISTORY_BYTES;

/// Why a valid layer could not be opened in an Edit session.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum EditSessionStartFailure {
    /// The shared history could not retain the baseline required by Cancel.
    HistoryCapacityUnavailable,
}

pub(crate) struct EditModeController {
    state: EditModeState,
    history: WorkspaceHistoryHandle,
    history_scope: Option<SceneKey>,
    selections: FaceSelectionSet,
    active_layer_id: Option<SceneMeshId>,
    next_token: u64,
    /// Primary selection gesture, mutually exclusive with the other modes.
    gesture: SelectGesture,
    /// Lasso mode: surface when false, through-mesh when true.
    through_mesh: bool,
    /// Workspace checkpoint held until Done or Cancel.
    edit_checkpoint: Option<EditCheckpointId>,
    /// Dirty marker for the whole session.
    session_dirty: bool,
    /// Layer the live session targets; cleared on Done/Cancel.
    session_layer_id: Option<SceneMeshId>,
    /// Whether the last edit stored its snapshot.
    last_snapshot_stored: bool,
    pending_history_command: Option<HistoryCommandId>,
    session_start_failure: Option<EditSessionStartFailure>,
}

impl Default for EditModeController {
    fn default() -> Self {
        Self::new(DEFAULT_UNDO_COUNT, DEFAULT_UNDO_BYTES)
    }
}

impl EditModeController {
    pub(crate) fn new(max_undo_count: usize, max_undo_bytes: usize) -> Self {
        Self::new_with_history(
            WorkspaceHistory::shared(max_undo_count, max_undo_bytes),
            None,
        )
    }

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

    /// Whether the freehand lasso owns the primary viewport drag.
    pub(crate) fn lasso_armed(&self) -> bool {
        matches!(self.gesture, SelectGesture::Lasso)
    }

    /// Whether the Object pick owns the primary click.
    pub(crate) fn object_mode(&self) -> bool {
        matches!(self.gesture, SelectGesture::Object)
    }

    /// Arm or disarm lasso capture. Returns true when the gesture changed.
    pub(crate) fn set_lasso_armed(&mut self, armed: bool) -> bool {
        self.set_gesture(if armed {
            SelectGesture::Lasso
        } else {
            SelectGesture::Marquee
        })
    }

    /// Arm or disarm Object pick. Returns true when the gesture changed.
    pub(crate) fn set_object_mode(&mut self, active: bool) -> bool {
        self.set_gesture(if active {
            SelectGesture::Object
        } else {
            SelectGesture::Marquee
        })
    }

    /// Switch the primary gesture, returning whether it changed.
    fn set_gesture(&mut self, next: SelectGesture) -> bool {
        if self.gesture == next {
            return false;
        }
        self.gesture = next;
        true
    }

    /// Current lasso selection mode (false = surface/front-facing, true = through-mesh).
    pub(crate) fn through_mesh(&self) -> bool {
        self.through_mesh
    }

    pub(crate) fn session_layer_id(&self) -> Option<SceneMeshId> {
        self.session_layer_id
    }

    pub(crate) fn has_active_session(&self) -> bool {
        self.edit_checkpoint.is_some()
    }

    /// Consume the reason the latest Edit-session entry failed, if any.
    pub(crate) fn take_session_start_failure(&mut self) -> Option<EditSessionStartFailure> {
        self.session_start_failure.take()
    }

    /// Toggle the surface/through-mesh selection mode. Returns true when changed.
    pub(crate) fn set_through_mesh(&mut self, through_mesh: bool) -> bool {
        if self.through_mesh == through_mesh {
            return false;
        }
        self.through_mesh = through_mesh;
        true
    }

    #[cfg(test)]
    pub(crate) fn state(&self) -> &EditModeState {
        &self.state
    }

    #[cfg(test)]
    pub(crate) fn active_layer(&self) -> Option<LayerKey> {
        self.state.active_layer()
    }

    #[cfg(test)]
    pub(crate) fn undo_len(&self) -> usize {
        self.history.borrow().undo_len(self.history_scope)
    }

    pub(crate) fn next_history_step(&self, direction: HistoryDirection) -> Option<HistoryStepInfo> {
        self.history
            .borrow()
            .top_step(self.history_scope, direction)
    }

    /// Move to a fresh scene lifetime after Replace.
    pub(crate) fn rebind_scene_scope(&mut self, new_key: SceneKey) {
        self.clear();
        self.history_scope = Some(new_key);
    }
}
