//! The command store: entry records, identity allocation, and eviction.

use std::collections::{HashMap, HashSet, VecDeque};

use occluview_core::Scene;

use super::{
    EditCheckpointId, HistoryCommandId, HistoryPayload, HistoryStepKind, SceneKey, WorkspaceHistory,
};

/// A committed command. `bytes` is a caller estimate; `applied` means its
/// snapshot is live on the undo side.
pub(super) struct HistoryEntry {
    pub(super) id: HistoryCommandId,
    pub(super) participants: Vec<SceneKey>,
    pub(super) owner: EntryOwner,
    pub(super) kind: HistoryStepKind,
    pub(super) payload: Box<dyn HistoryPayload>,
    pub(super) bytes: usize,
    pub(super) on_undo_stack: bool,
}
/// A reserved command awaiting commit. A transfer carries the eviction plan
/// calculated during preflight.
pub(super) struct PendingEntry {
    pub(super) id: HistoryCommandId,
    pub(super) participants: Vec<SceneKey>,
    pub(super) owner: EntryOwner,
    pub(super) kind: HistoryStepKind,
    pub(super) payload: Box<dyn HistoryPayload>,
    pub(super) bytes: usize,
    /// Oldest-command removals reserved during transfer preflight. They are
    /// applied only if the document transaction commits successfully.
    pub(super) eviction_plan: Vec<HistoryCommandId>,
}
/// Where a command belongs. Standalone controllers use a private local
/// timeline, scene edits belong to one scene, and transfers link two scenes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum EntryOwner {
    Standalone,
    Scene(SceneKey),
    Transfer,
}
/// Arguments for reserving a pending command.
pub(super) struct PendingReservation<T> {
    pub(super) participants: Vec<SceneKey>,
    pub(super) owner: EntryOwner,
    pub(super) kind: HistoryStepKind,
    pub(super) payload: T,
    pub(super) bytes: usize,
}
/// One scene's undo and redo stacks of command ids.
#[derive(Clone, Default)]
pub(super) struct SceneTimeline {
    pub(super) undo: VecDeque<HistoryCommandId>,
    /// Commands are appended as they are undone; the newest redo is at back.
    pub(super) redo: VecDeque<HistoryCommandId>,
}
/// Baseline and timeline heads captured when an Edit session opens.
pub(super) struct EditCheckpoint {
    pub(super) scope: Option<SceneKey>,
    pub(super) baseline: Scene,
    pub(super) baseline_bytes: usize,
    /// First id allocated after the checkpoint. Undo/Redo in an open Edit
    /// session cannot cross this boundary into earlier committed work.
    pub(super) first_session_command: HistoryCommandId,
    pub(super) undo_at_start: VecDeque<HistoryCommandId>,
    pub(super) redo_at_start: VecDeque<HistoryCommandId>,
    /// The pre-session redo branch stays parked until Done, so Cancel can
    /// restore it even after the first real edit commits.
    pub(super) redo_parked: bool,
}

impl WorkspaceHistory {
    /// Whether this scene still owns history references besides `except`.
    ///
    /// Auto-created destinations must stay alive while another undo/redo
    /// command still refers to their timeline. Checkpoint snapshots and pending
    /// reservations also count because they can restore those references later.
    pub(crate) fn has_other_commands_for_scene(
        &self,
        scope: SceneKey,
        except: HistoryCommandId,
    ) -> bool {
        self.timelines.get(&Some(scope)).is_some_and(|timeline| {
            timeline
                .undo
                .iter()
                .chain(&timeline.redo)
                .any(|id| *id != except)
        }) || self
            .pending
            .values()
            .any(|entry| entry.id != except && entry.participants.contains(&scope))
            || self.checkpoints.values().any(|checkpoint| {
                checkpoint.scope == Some(scope)
                    && checkpoint
                        .undo_at_start
                        .iter()
                        .chain(&checkpoint.redo_at_start)
                        .any(|id| *id != except)
            })
    }
    pub(super) fn reserve_pending<T: HistoryPayload>(
        &mut self,
        reservation: PendingReservation<T>,
    ) -> Option<HistoryCommandId> {
        // The snapshot shares immutable geometry. Resolve the transaction
        // before expiring older history, so an error/no-op preserves Undo.
        if self.max_count == 0 {
            return None;
        }
        self.insert_pending_reservation(reservation, Vec::new())
    }
    pub(super) fn reserve_transfer_pending<T: HistoryPayload>(
        &mut self,
        reservation: PendingReservation<T>,
        eviction_plan: Vec<HistoryCommandId>,
    ) -> Option<HistoryCommandId> {
        if self.max_count == 0 {
            return None;
        }
        self.insert_pending_reservation(reservation, eviction_plan)
    }
    fn insert_pending_reservation<T: HistoryPayload>(
        &mut self,
        reservation: PendingReservation<T>,
        eviction_plan: Vec<HistoryCommandId>,
    ) -> Option<HistoryCommandId> {
        let id = self.allocate_command_id()?;
        let mut unique_participants = Vec::with_capacity(reservation.participants.len());
        for participant in reservation.participants {
            if !unique_participants.contains(&participant) {
                unique_participants.push(participant);
            }
        }
        self.pending.insert(
            id,
            PendingEntry {
                id,
                participants: unique_participants,
                owner: reservation.owner,
                kind: reservation.kind,
                payload: Box::new(reservation.payload),
                bytes: reservation.bytes,
                eviction_plan,
            },
        );
        self.recount_bytes();
        Some(id)
    }
    /// Store a committed entry; no budget check happens here. The caller trims
    /// to the budget afterwards.
    pub(super) fn record_committed(&mut self, entry: HistoryEntry) {
        self.entry_order.push_back(entry.id);
        self.entries.insert(entry.id, entry);
    }
    fn allocate_command_id(&mut self) -> Option<HistoryCommandId> {
        let id = self.next_command_id?;
        self.next_command_id = id.checked_add(1);
        Some(id)
    }
    pub(super) fn allocate_checkpoint_id(&mut self) -> Option<EditCheckpointId> {
        let id = self.next_checkpoint_id?;
        self.next_checkpoint_id = id.checked_add(1);
        Some(id)
    }
    pub(super) fn invalidate_redo_branch(&mut self, scope: Option<SceneKey>) {
        let Some(timeline) = self.timelines.get(&scope) else {
            return;
        };
        let ids = timeline.redo.iter().copied().collect::<HashSet<_>>();
        if ids.is_empty() {
            return;
        }
        self.remove_commands_with_linked_prefixes(ids);
    }
    /// Remove the given ids plus the linked prefix entries they depend on, then
    /// recount bytes.
    pub(super) fn remove_commands_with_linked_prefixes(
        &mut self,
        remove: HashSet<HistoryCommandId>,
    ) {
        let mut timelines = self.eviction_timelines();
        let remove = Self::collect_linked_prefixes(&self.entries, &mut timelines, remove);
        for id in remove {
            self.remove_single_command(id);
        }
        self.recount_bytes();
    }
    /// Extend `remove` with the earlier commands a candidate depends on. A
    /// transfer sits in two timelines, so removing it also invalidates the
    /// prefix behind it on either side.
    pub(super) fn collect_linked_prefixes(
        entries: &HashMap<HistoryCommandId, HistoryEntry>,
        timelines: &mut HashMap<Option<SceneKey>, SceneTimeline>,
        mut remove: HashSet<HistoryCommandId>,
    ) -> HashSet<HistoryCommandId> {
        let mut pending_ids = remove.iter().copied().collect::<VecDeque<_>>();
        while let Some(id) = pending_ids.pop_front() {
            let Some(entry) = entries.get(&id) else {
                continue;
            };
            let participants = entry.participants.clone();
            if participants.len() < 2 {
                continue;
            }
            let on_undo_stack = entry.on_undo_stack;
            for scope in participants {
                let key = Some(scope);
                let Some(timeline) = timelines.get(&key) else {
                    continue;
                };
                let matching_list = if on_undo_stack {
                    &timeline.undo
                } else {
                    &timeline.redo
                };
                let Some(index) = matching_list.iter().position(|candidate| *candidate == id)
                else {
                    continue;
                };
                let prefix = matching_list
                    .iter()
                    .take(index + 1)
                    .copied()
                    .collect::<Vec<_>>();
                let Some(timeline) = timelines.get_mut(&key) else {
                    continue;
                };
                let list = if on_undo_stack {
                    &mut timeline.undo
                } else {
                    &mut timeline.redo
                };
                for candidate in prefix {
                    if remove.insert(candidate) {
                        pending_ids.push_back(candidate);
                    }
                    list.retain(|entry_id| *entry_id != candidate);
                }
            }
        }
        remove
    }
    /// Remove one command from entries, checkpoints, timelines, and entry order.
    fn remove_single_command(&mut self, id: HistoryCommandId) {
        if self.entries.remove(&id).is_some() {
            for checkpoint in self.checkpoints.values_mut() {
                checkpoint.undo_at_start.retain(|entry_id| *entry_id != id);
                checkpoint.redo_at_start.retain(|entry_id| *entry_id != id);
            }
            for timeline in self.timelines.values_mut() {
                timeline.undo.retain(|entry_id| *entry_id != id);
                timeline.redo.retain(|entry_id| *entry_id != id);
            }
        }
        self.entry_order.retain(|entry_id| *entry_id != id);
    }
}
