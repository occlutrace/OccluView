//! Edit checkpoints: the baseline an Edit session can cancel back to.

use std::collections::HashSet;

use occluview_core::Scene;

use super::journal::EditCheckpoint;
use super::{EditCheckpointId, SceneKey, WorkspaceHistory};

impl WorkspaceHistory {
    /// Whether an Edit checkpoint is open for the given scene.
    pub(crate) fn has_active_edit_checkpoint(&self, scope: SceneKey) -> bool {
        self.checkpoints
            .values()
            .any(|checkpoint| checkpoint.scope == Some(scope))
    }
    /// Open a checkpoint at `baseline`; `None` if `scope` already has one or an id
    /// is exhausted.
    pub(crate) fn begin_edit_checkpoint(
        &mut self,
        scope: Option<SceneKey>,
        baseline: Scene,
        baseline_bytes: usize,
    ) -> Option<EditCheckpointId> {
        // Cancel must retain the entry scene even when the retention target is full.
        if self
            .checkpoints
            .values()
            .any(|checkpoint| checkpoint.scope == scope)
        {
            return None;
        }
        let first_session_command = self.next_command_id?;
        let id = self.allocate_checkpoint_id()?;
        let (undo_at_start, redo_at_start) = {
            let timeline = self.timelines.entry(scope).or_default();
            (timeline.undo.clone(), timeline.redo.clone())
        };
        self.checkpoints.insert(
            id,
            EditCheckpoint {
                scope,
                baseline,
                baseline_bytes,
                first_session_command,
                undo_at_start,
                redo_at_start,
                redo_parked: false,
            },
        );
        self.recount_bytes();
        Some(id)
    }
    /// Drop the protected baseline, leaving the session's commands for ordinary Undo.
    pub(crate) fn finish_edit_checkpoint(&mut self, checkpoint_id: EditCheckpointId) -> bool {
        let Some(checkpoint) = self.checkpoints.remove(&checkpoint_id) else {
            return false;
        };
        if checkpoint.redo_parked {
            self.remove_commands_with_linked_prefixes(
                checkpoint.redo_at_start.iter().copied().collect(),
            );
        }
        self.trim_to_budget();
        true
    }
    /// Restore the scene captured on entry and the pre-session undo/redo heads.
    pub(crate) fn cancel_edit_checkpoint(
        &mut self,
        checkpoint_id: EditCheckpointId,
    ) -> Option<Scene> {
        let checkpoint = self.checkpoints.remove(&checkpoint_id)?;
        let scope = checkpoint.scope;
        let mut discard = HashSet::new();
        if let Some(timeline) = self.timelines.get(&scope) {
            discard.extend(
                timeline
                    .undo
                    .iter()
                    .chain(timeline.redo.iter())
                    .copied()
                    .filter(|id| *id >= checkpoint.first_session_command),
            );
        }
        self.remove_commands_with_linked_prefixes(discard);

        if let Some(timeline) = self.timelines.get_mut(&scope) {
            timeline.undo = checkpoint.undo_at_start;
            timeline.redo = checkpoint.redo_at_start;
            timeline.undo.retain(|id| self.entries.contains_key(id));
            timeline.redo.retain(|id| self.entries.contains_key(id));
        }
        self.trim_to_budget();
        Some(checkpoint.baseline)
    }
    /// Park the pre-session redo branch on the first session edit; later edits
    /// discard it.
    pub(super) fn invalidate_redo_before_edit(&mut self, scope: Option<SceneKey>) {
        let checkpoint_id = self
            .checkpoints
            .iter()
            .find_map(|(id, checkpoint)| (checkpoint.scope == scope).then_some(*id));
        let Some(checkpoint_id) = checkpoint_id else {
            self.invalidate_redo_branch(scope);
            return;
        };
        let Some(checkpoint) = self.checkpoints.get_mut(&checkpoint_id) else {
            return;
        };
        if !checkpoint.redo_parked {
            checkpoint.redo_parked = true;
            if let Some(timeline) = self.timelines.get_mut(&scope) {
                // At the first session edit every visible redo is from the pre-session branch.
                timeline.redo.clear();
            }
            return;
        }
        // A visible redo was created by undoing this session's edit, so a new edit kills it.
        self.invalidate_redo_branch(scope);
    }
}
