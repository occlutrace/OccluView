//! Scene edits: pending commands, navigation, and scope teardown.

use std::any::Any;
use std::collections::HashSet;

use occluview_core::SceneMeshId;

use super::journal::{EntryOwner, HistoryEntry, PendingReservation};
use super::{
    HistoryCommandId, HistoryDirection, HistoryPayload, HistorySnapshot, HistoryStepInfo,
    HistoryStepKind, SceneKey, WorkspaceHistory,
};

impl WorkspaceHistory {
    /// Reserves a pending layer or scene edit; `None` for other kinds, a disabled
    /// history, or an exhausted id space. Admission is not budget-checked; commit evicts.
    pub(crate) fn push_pending_edit<T: HistoryPayload>(
        &mut self,
        scope: Option<SceneKey>,
        kind: HistoryStepKind,
        payload: T,
        bytes: usize,
    ) -> Option<HistoryCommandId> {
        if !matches!(
            kind,
            HistoryStepKind::LayerEdit { .. } | HistoryStepKind::SceneEdit { .. }
        ) {
            return None;
        }
        let owner = scope.map_or(EntryOwner::Standalone, EntryOwner::Scene);
        let id = self.reserve_pending(PendingReservation {
            participants: scope.into_iter().collect(),
            owner,
            kind,
            payload,
            bytes,
        })?;
        Some(id)
    }

    /// Update the pending payload of type `T`; `false` if the id is absent or holds another type.
    pub(crate) fn update_pending<T: Any>(
        &mut self,
        id: HistoryCommandId,
        update: impl FnOnce(&mut T),
    ) -> bool {
        let Some(entry) = self.pending.get_mut(&id) else {
            return false;
        };
        let Some(payload) = entry.payload.downcast_mut::<T>() else {
            return false;
        };
        update(payload);
        self.recount_bytes();
        true
    }

    /// Move a pending edit into the undo timeline; `false` if absent or a transfer.
    pub(crate) fn commit_pending_edit(&mut self, id: HistoryCommandId) -> bool {
        let Some(pending) = self.pending.remove(&id) else {
            return false;
        };
        let scope = match pending.owner {
            EntryOwner::Standalone => None,
            EntryOwner::Scene(scene) => Some(scene),
            EntryOwner::Transfer => {
                self.pending.insert(id, pending);
                return false;
            }
        };
        self.invalidate_redo_before_edit(scope);
        self.record_committed(HistoryEntry {
            id,
            participants: Vec::new(),
            owner: pending.owner,
            kind: pending.kind,
            payload: pending.payload,
            bytes: pending.bytes,
            on_undo_stack: true,
        });
        let timeline = self.timelines.entry(scope).or_default();
        timeline.undo.push_back(id);
        self.trim_to_budget_keep(Some(id));
        self.entries.contains_key(&id)
    }

    /// Drop a pending command and recount the ledger; `false` if `id` is not pending.
    pub(crate) fn discard_pending(&mut self, id: HistoryCommandId) -> bool {
        let Some(_pending) = self.pending.remove(&id) else {
            return false;
        };
        self.recount_bytes();
        true
    }

    /// Top of the stack; `None` when empty, or when the head predates the open
    /// checkpoint's first session command.
    pub(crate) fn top_step(
        &self,
        scope: Option<SceneKey>,
        direction: HistoryDirection,
    ) -> Option<HistoryStepInfo> {
        let timeline = self.timelines.get(&scope)?;
        let id = match direction {
            HistoryDirection::Undo => *timeline.undo.back()?,
            HistoryDirection::Redo => *timeline.redo.back()?,
        };
        if let Some(checkpoint) = self.checkpoints.values().find(|item| item.scope == scope)
            && id < checkpoint.first_session_command
        {
            return None;
        }
        let entry = self.entries.get(&id)?;
        let participants = match entry.owner {
            EntryOwner::Standalone => Vec::new(),
            EntryOwner::Scene(scene) => vec![scene],
            EntryOwner::Transfer => entry.participants.clone(),
        };
        Some(HistoryStepInfo {
            command_id: id,
            kind: entry.kind,
            participants,
        })
    }

    /// Stored payload of type `T`; `None` for an unknown id, a pending id, or another type.
    pub(crate) fn payload<T: Any>(&self, id: HistoryCommandId) -> Option<&T> {
        self.entries.get(&id)?.payload.downcast_ref::<T>()
    }

    /// Swap the live value with the stored `T`; `None` unless `id` heads the
    /// `direction` stack, is not a transfer, and holds `T`.
    pub(crate) fn navigate_edit<T: HistoryPayload>(
        &mut self,
        scope: Option<SceneKey>,
        direction: HistoryDirection,
        id: HistoryCommandId,
        current: HistorySnapshot<T>,
    ) -> Option<T> {
        let step = self.top_step(scope, direction)?;
        if step.command_id != id
            || matches!(step.kind, HistoryStepKind::Transfer)
            || self.entries.get(&id)?.payload.downcast_ref::<T>().is_none()
        {
            return None;
        }
        let snapshot = {
            let entry = self.entries.get_mut(&id)?;
            entry.bytes = current.bytes;
            entry.on_undo_stack = direction == HistoryDirection::Redo;
            std::mem::replace(&mut entry.payload, Box::new(current.value))
        };
        let restored = *snapshot.downcast::<T>().ok()?;
        let timeline = self.timelines.get_mut(&scope)?;
        match direction {
            HistoryDirection::Undo => {
                timeline.undo.pop_back();
                timeline.redo.push_back(id);
            }
            HistoryDirection::Redo => {
                timeline.redo.pop_back();
                timeline.undo.push_back(id);
            }
        }
        self.trim_to_budget_keep(Some(id));
        Some(restored)
    }

    /// Drop `scope`'s committed and pending edit steps of layers `live` rejects.
    pub(crate) fn clear_missing_layers(
        &mut self,
        scope: Option<SceneKey>,
        live: impl Fn(SceneMeshId) -> bool,
    ) {
        let gone = |kind: HistoryStepKind| match kind {
            HistoryStepKind::LayerEdit { layer_id } | HistoryStepKind::SceneEdit { layer_id } => {
                !live(layer_id)
            }
            HistoryStepKind::Transfer => false,
        };
        let ids = self
            .entries
            .iter()
            .filter_map(|(id, entry)| {
                (belongs_to_scope(scope, entry.owner, &entry.participants) && gone(entry.kind))
                    .then_some(*id)
            })
            .collect::<HashSet<_>>();
        let pending_ids = self
            .pending
            .iter()
            .filter_map(|(id, pending)| {
                (belongs_to_scope(scope, pending.owner, &pending.participants)
                    && gone(pending.kind))
                .then_some(*id)
            })
            .collect::<Vec<_>>();
        self.remove_commands_with_linked_prefixes(ids);
        for id in pending_ids {
            self.discard_pending(id);
        }
        self.trim_to_budget();
    }

    /// Remove every entry, pending command, and timeline that belong to `scope`; `None`
    /// is standalone.
    pub(crate) fn clear_scope(&mut self, scope: Option<SceneKey>) {
        let ids = self
            .entries
            .iter()
            .filter_map(|(id, entry)| {
                belongs_to_scope(scope, entry.owner, &entry.participants).then_some(*id)
            })
            .collect::<HashSet<_>>();
        self.remove_commands_with_linked_prefixes(ids);
        self.timelines.remove(&scope);
        let pending_ids = self
            .pending
            .iter()
            .filter_map(|(id, pending)| {
                belongs_to_scope(scope, pending.owner, &pending.participants).then_some(*id)
            })
            .collect::<Vec<_>>();
        for id in pending_ids {
            self.discard_pending(id);
        }
        self.trim_to_budget();
    }

    /// Retire a scene lifetime, releasing its edit baseline.
    pub(crate) fn close_scope(&mut self, scope: Option<SceneKey>) {
        let checkpoint_ids = self
            .checkpoints
            .iter()
            .filter_map(|(id, checkpoint)| (checkpoint.scope == scope).then_some(*id))
            .collect::<Vec<_>>();
        for id in checkpoint_ids {
            self.checkpoints.remove(&id);
        }
        self.clear_scope(scope);
    }
}

fn belongs_to_scope(scope: Option<SceneKey>, owner: EntryOwner, participants: &[SceneKey]) -> bool {
    match (scope, owner) {
        (None, EntryOwner::Standalone) => true,
        (Some(key), EntryOwner::Scene(scene)) => key == scene,
        (Some(key), EntryOwner::Transfer) => participants.contains(&key),
        _ => false,
    }
}
