//! One command journal shared by every scene in an app workspace.
//! Each scope has undo and redo timelines; a transfer links two scene timelines.
//! Retention is a soft target: commit, edit navigation, checkpoint close, scope
//! clear, and limit changes trim it; a step over the byte target is kept.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;

use occluview_core::SceneMeshId;

use super::id::{PaneId, SceneKey};
use super::layout::WorkspaceLayout;

mod budget;
mod checkpoint;
mod edit;
mod journal;
mod payload;
#[cfg(test)]
mod tests;
mod transfer;

pub(crate) use self::budget::MemoryContribution;
use self::journal::{EditCheckpoint, HistoryEntry, PendingEntry, SceneTimeline};
pub(crate) use self::payload::HistoryPayload;

/// Default byte target for the shared journal.
pub(crate) const DEFAULT_HISTORY_BYTES: usize = 1024 * 1024 * 1024;

/// Default command-count target; `usize::MAX` disables the count limit.
pub(crate) const DEFAULT_HISTORY_COUNT: usize = usize::MAX;

/** Shared handle to the workspace history journal. */
pub(crate) type WorkspaceHistoryHandle = Rc<RefCell<WorkspaceHistory>>;

/** Identifier of one history command. */
pub(crate) type HistoryCommandId = u64;

/** Identifier of one edit-session checkpoint. */
pub(crate) type EditCheckpointId = u64;

/** Direction a history timeline is traversed. */
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum HistoryDirection {
    Undo,
    Redo,
}

/// What a history step restores: one layer, the whole scene, or a transfer between scenes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum HistoryStepKind {
    LayerEdit {
        layer_id: SceneMeshId,
    },
    SceneEdit {
        /// Layer whose edit opened the session; the snapshot covers the whole scene.
        layer_id: SceneMeshId,
    },
    Transfer,
}

/// A timeline head: the command id, the kind of step, and the scenes it touches.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct HistoryStepInfo {
    pub(crate) command_id: HistoryCommandId,
    pub(crate) kind: HistoryStepKind,
    pub(crate) participants: Vec<SceneKey>,
}

/** Why a transfer history step was refused. */
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::app::workspace) enum HistoryRecordError {
    EmptyTransfer,
    SameSceneTransfer,
    EditSessionActive(SceneKey),
    /// No transfer command with this id.
    UnknownCommand(HistoryCommandId),
    /// History cannot take a step: the count limit is zero or command ids are exhausted.
    BudgetExceeded,
}

/** Why a transfer undo or redo step was refused. */
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::app::workspace) enum HistoryNavigateError {
    UnknownCommand(HistoryCommandId),
    CommandNotAtHead(HistoryCommandId),
    SceneClosed(SceneKey),
    EditSessionActive(SceneKey),
}

/** One transferred layer with its source and destination indices and hidden-stack positions. */
#[derive(Clone, Debug)]
pub(in crate::app::workspace) struct TransferredLayer {
    pub(in crate::app::workspace) layer_id: SceneMeshId,
    pub(in crate::app::workspace) source_index: usize,
    pub(in crate::app::workspace) destination_index: usize,
    pub(in crate::app::workspace) source_path: Option<PathBuf>,
    pub(in crate::app::workspace) source_hidden_stack_position: Option<usize>,
    pub(in crate::app::workspace) destination_hidden_stack_position: Option<usize>,
}

/** Destination scene created by a transfer, with its pane, name, and before/after layouts. */
#[derive(Clone, Debug)]
pub(in crate::app::workspace) struct AutoCreatedDestination {
    pub(in crate::app::workspace) pane_id: PaneId,
    pub(in crate::app::workspace) name: String,
    pub(in crate::app::workspace) previous_layout: WorkspaceLayout,
    pub(in crate::app::workspace) previous_saved_split: Option<WorkspaceLayout>,
    pub(in crate::app::workspace) layout_with_destination: WorkspaceLayout,
    /// Undo keeps the auto-created scene when it has other history or was touched.
    pub(in crate::app::workspace) preserve_on_undo: bool,
    /// Set by Undo; Redo recreates the scene when this is false and the scene is gone.
    pub(in crate::app::workspace) retained_after_undo: bool,
}

/** Replay data for one transfer step between two scenes. */
#[derive(Clone, Debug)]
pub(in crate::app::workspace) struct TransferRecord {
    pub(in crate::app::workspace) source: SceneKey,
    pub(in crate::app::workspace) destination: SceneKey,
    pub(in crate::app::workspace) layers: Vec<TransferredLayer>,
    pub(in crate::app::workspace) auto_created_destination: Option<AutoCreatedDestination>,
    pub(in crate::app::workspace) destination_was_uninitialized: bool,
    pub(in crate::app::workspace) source_focused_layer_before: Option<SceneMeshId>,
    pub(in crate::app::workspace) destination_focused_layer_before: Option<SceneMeshId>,
    pub(in crate::app::workspace) active_scene_before: SceneKey,
    pub(in crate::app::workspace) active_scene_after: SceneKey,
}

/// Payload value plus the caller's byte estimate.
pub(crate) struct HistorySnapshot<T> {
    pub(crate) value: T,
    pub(crate) bytes: usize,
}

/// One command store with a timeline view per scene; a `None` scope is standalone.
pub(crate) struct WorkspaceHistory {
    timelines: HashMap<Option<SceneKey>, SceneTimeline>,
    entries: HashMap<HistoryCommandId, HistoryEntry>,
    pending: HashMap<HistoryCommandId, PendingEntry>,
    checkpoints: HashMap<EditCheckpointId, EditCheckpoint>,
    entry_order: VecDeque<HistoryCommandId>,
    next_command_id: Option<HistoryCommandId>,
    next_checkpoint_id: Option<EditCheckpointId>,
    used_bytes: usize,
    max_count: usize,
    max_bytes: usize,
}

impl WorkspaceHistory {
    fn new(max_count: usize, max_bytes: usize) -> Self {
        Self {
            timelines: HashMap::new(),
            entries: HashMap::new(),
            pending: HashMap::new(),
            checkpoints: HashMap::new(),
            entry_order: VecDeque::new(),
            next_command_id: Some(1),
            next_checkpoint_id: Some(1),
            used_bytes: 0,
            max_count,
            max_bytes,
        }
    }

    /** Create a shared journal with the given count and byte targets. */
    pub(crate) fn shared(max_count: usize, max_bytes: usize) -> WorkspaceHistoryHandle {
        Rc::new(RefCell::new(Self::new(max_count, max_bytes)))
    }

    /// Bytes retained by history entries, pending commands, and checkpoints.
    pub(crate) fn used_bytes(&self) -> usize {
        self.used_bytes
    }

    #[cfg(test)]
    pub(crate) fn undo_len(&self, scope: Option<SceneKey>) -> usize {
        self.timelines
            .get(&scope)
            .map_or(0, |timeline| timeline.undo.len())
    }
}

impl Default for WorkspaceHistory {
    fn default() -> Self {
        Self::new(DEFAULT_HISTORY_COUNT, DEFAULT_HISTORY_BYTES)
    }
}
