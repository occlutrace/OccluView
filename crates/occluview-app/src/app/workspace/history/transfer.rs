//! The two-scene transfer: prepare, commit, and linked navigation.

use super::journal::{EntryOwner, HistoryEntry, PendingReservation};
use super::{
    HistoryCommandId, HistoryDirection, HistoryNavigateError, HistoryRecordError, HistoryStepKind,
    SceneKey, TransferRecord, WorkspaceHistory,
};

impl WorkspaceHistory {
    /// Reserve a pending transfer with the caller's byte estimate; rejects equal scenes,
    /// empty layers, or an active edit session.
    pub(in crate::app::workspace) fn prepare_transfer(
        &mut self,
        record: TransferRecord,
        bytes: usize,
    ) -> Result<HistoryCommandId, HistoryRecordError> {
        if record.source == record.destination {
            return Err(HistoryRecordError::SameSceneTransfer);
        }
        if record.layers.is_empty() {
            return Err(HistoryRecordError::EmptyTransfer);
        }
        for scope in [record.source, record.destination] {
            if self.has_active_edit_checkpoint(scope) {
                return Err(HistoryRecordError::EditSessionActive(scope));
            }
        }
        let eviction_plan = self
            .evict_for(bytes, 1, None)
            .ok_or(HistoryRecordError::BudgetExceeded)?;
        let id = self
            .reserve_pending(
                PendingReservation {
                    participants: vec![record.source, record.destination],
                    owner: EntryOwner::Transfer,
                    kind: HistoryStepKind::Transfer,
                    payload: record,
                    bytes,
                },
                eviction_plan,
            )
            .ok_or(HistoryRecordError::BudgetExceeded)?;
        Ok(id)
    }

    /// Call after the caller has changed both documents; rechecks the edit guard.
    pub(in crate::app::workspace) fn commit_transfer(
        &mut self,
        id: HistoryCommandId,
    ) -> Result<(), HistoryRecordError> {
        let pending = self
            .pending
            .get(&id)
            .ok_or(HistoryRecordError::UnknownCommand(id))?;
        if pending.kind != HistoryStepKind::Transfer || pending.participants.len() != 2 {
            return Err(HistoryRecordError::UnknownCommand(id));
        }
        let scopes = pending.participants.clone();
        let prepared_evictions = pending.eviction_plan.clone();
        for scope in &scopes {
            if self.has_active_edit_checkpoint(*scope) {
                return Err(HistoryRecordError::EditSessionActive(*scope));
            }
        }
        let current_evictions = self
            .evict_for(0, 0, None)
            .ok_or(HistoryRecordError::BudgetExceeded)?;
        let evictions = if current_evictions == prepared_evictions {
            prepared_evictions
        } else {
            current_evictions
        };
        self.remove_commands_with_linked_prefixes(evictions.into_iter().collect());
        let pending = self
            .pending
            .remove(&id)
            .ok_or(HistoryRecordError::UnknownCommand(id))?;
        for scope in &scopes {
            self.invalidate_redo_branch(Some(*scope));
        }
        self.record_committed(HistoryEntry {
            id,
            participants: scopes.clone(),
            owner: EntryOwner::Transfer,
            kind: HistoryStepKind::Transfer,
            payload: pending.payload,
            bytes: pending.bytes,
            on_undo_stack: true,
        });
        for scope in scopes {
            self.timelines
                .entry(Some(scope))
                .or_default()
                .undo
                .push_back(id);
        }
        self.trim_to_budget_keep(Some(id));
        if self.entries.contains_key(&id) {
            Ok(())
        } else {
            Err(HistoryRecordError::BudgetExceeded)
        }
    }

    /// Stored transfer record for `id`; `None` unless `id` is a committed transfer.
    pub(in crate::app::workspace) fn transfer_payload(
        &self,
        id: HistoryCommandId,
    ) -> Option<&TransferRecord> {
        let entry = self.entries.get(&id)?;
        (entry.kind == HistoryStepKind::Transfer)
            .then(|| entry.payload.downcast_ref::<TransferRecord>())
            .flatten()
    }

    /// Mutate the stored transfer record; `false` unless `id` is a committed transfer.
    pub(in crate::app::workspace) fn update_transfer_record(
        &mut self,
        id: HistoryCommandId,
        update: impl FnOnce(&mut TransferRecord),
    ) -> bool {
        let Some(entry) = self.entries.get_mut(&id) else {
            return false;
        };
        if entry.kind != HistoryStepKind::Transfer {
            return false;
        }
        let Some(record) = entry.payload.downcast_mut::<TransferRecord>() else {
            return false;
        };
        update(record);
        true
    }

    /// Check the auto-created-pane Redo case that does not depend on the replacement key.
    pub(in crate::app::workspace) fn validate_destination_rekey_preconditions(
        &self,
        id: HistoryCommandId,
        old_key: SceneKey,
    ) -> Result<(), HistoryNavigateError> {
        self.validate_navigation(id, HistoryDirection::Redo)?;
        let entry = self
            .entries
            .get(&id)
            .ok_or(HistoryNavigateError::UnknownCommand(id))?;
        let record = entry
            .payload
            .downcast_ref::<TransferRecord>()
            .ok_or(HistoryNavigateError::UnknownCommand(id))?;
        let auto = record
            .auto_created_destination
            .as_ref()
            .ok_or(HistoryNavigateError::CommandNotAtHead(id))?;
        if record.destination != old_key || auto.preserve_on_undo || auto.retained_after_undo {
            return Err(HistoryNavigateError::CommandNotAtHead(id));
        }
        let old_timeline = self
            .timelines
            .get(&Some(old_key))
            .ok_or(HistoryNavigateError::SceneClosed(old_key))?;
        if !old_timeline.undo.is_empty()
            || old_timeline.redo.len() != 1
            || old_timeline.redo.back() != Some(&id)
        {
            return Err(HistoryNavigateError::CommandNotAtHead(id));
        }
        Ok(())
    }

    /// Check the auto-created-pane Redo case before the caller mutates its workspace.
    pub(in crate::app::workspace) fn validate_destination_rekey(
        &self,
        id: HistoryCommandId,
        old_key: SceneKey,
        new_key: SceneKey,
    ) -> Result<(), HistoryNavigateError> {
        if old_key == new_key || old_key.id != new_key.id {
            return Err(HistoryNavigateError::CommandNotAtHead(id));
        }
        self.validate_destination_rekey_preconditions(id, old_key)?;
        if self.timelines.contains_key(&Some(new_key)) {
            return Err(HistoryNavigateError::CommandNotAtHead(id));
        }
        Ok(())
    }

    /// Re-key the destination timeline and transfer record; fails unless
    /// `validate_destination_rekey` passes.
    pub(in crate::app::workspace) fn replace_destination_key(
        &mut self,
        id: HistoryCommandId,
        old_key: SceneKey,
        new_key: SceneKey,
    ) -> Result<(), HistoryNavigateError> {
        self.validate_destination_rekey(id, old_key, new_key)?;
        let timeline = self
            .timelines
            .remove(&Some(old_key))
            .ok_or(HistoryNavigateError::SceneClosed(old_key))?;
        self.timelines.insert(Some(new_key), timeline);
        let entry = self
            .entries
            .get_mut(&id)
            .ok_or(HistoryNavigateError::UnknownCommand(id))?;
        for participant in &mut entry.participants {
            if *participant == old_key {
                *participant = new_key;
            }
        }
        let record = entry
            .payload
            .downcast_mut::<TransferRecord>()
            .ok_or(HistoryNavigateError::UnknownCommand(id))?;
        record.destination = new_key;
        if record.active_scene_before == old_key {
            record.active_scene_before = new_key;
        }
        if record.active_scene_after == old_key {
            record.active_scene_after = new_key;
        }
        Ok(())
    }

    /// Requires `id` at the head of every participant timeline, with no participant in an
    /// edit session.
    pub(in crate::app::workspace) fn validate_navigation(
        &self,
        id: HistoryCommandId,
        direction: HistoryDirection,
    ) -> Result<(), HistoryNavigateError> {
        let entry = self
            .entries
            .get(&id)
            .ok_or(HistoryNavigateError::UnknownCommand(id))?;
        if direction == HistoryDirection::Undo && !entry.on_undo_stack
            || direction == HistoryDirection::Redo && entry.on_undo_stack
        {
            return Err(HistoryNavigateError::CommandNotAtHead(id));
        }
        for scope in &entry.participants {
            if self.has_active_edit_checkpoint(*scope) {
                return Err(HistoryNavigateError::EditSessionActive(*scope));
            }
            let Some(timeline) = self.timelines.get(&Some(*scope)) else {
                return Err(HistoryNavigateError::SceneClosed(*scope));
            };
            let actual = match direction {
                HistoryDirection::Undo => timeline.undo.back(),
                HistoryDirection::Redo => timeline.redo.back(),
            };
            if actual != Some(&id) {
                return Err(HistoryNavigateError::CommandNotAtHead(id));
            }
        }
        Ok(())
    }

    /// Move `id` to the opposite stack in every participant timeline after `validate_navigation`.
    pub(in crate::app::workspace) fn commit_navigation(
        &mut self,
        id: HistoryCommandId,
        direction: HistoryDirection,
    ) -> Result<(), HistoryNavigateError> {
        self.validate_navigation(id, direction)?;
        let participants = self
            .entries
            .get(&id)
            .ok_or(HistoryNavigateError::UnknownCommand(id))?
            .participants
            .clone();
        for scope in participants {
            let timeline = self
                .timelines
                .get_mut(&Some(scope))
                .ok_or(HistoryNavigateError::SceneClosed(scope))?;
            match direction {
                HistoryDirection::Undo => {
                    let popped = timeline.undo.pop_back();
                    debug_assert_eq!(popped, Some(id));
                    timeline.redo.push_back(id);
                }
                HistoryDirection::Redo => {
                    let popped = timeline.redo.pop_back();
                    debug_assert_eq!(popped, Some(id));
                    timeline.undo.push_back(id);
                }
            }
        }
        let entry = self
            .entries
            .get_mut(&id)
            .ok_or(HistoryNavigateError::UnknownCommand(id))?;
        entry.on_undo_stack = direction == HistoryDirection::Redo;
        Ok(())
    }
}
