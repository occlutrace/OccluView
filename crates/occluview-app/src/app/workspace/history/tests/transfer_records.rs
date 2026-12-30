use super::*;

#[test]
fn transfer_requires_both_timeline_heads_and_new_work_invalidates_both_redo_branches() {
    let source = scene_key(4, 1);
    let destination = scene_key(5, 1);
    let mut history = WorkspaceHistory::new(16, 1024);
    let _source_old = layer_edit(&mut history, source, "source before");
    let transfer = commit_transfer(&mut history, source, destination, false);
    assert_eq!(
        history
            .transfer_payload(transfer)
            .map(|record| record.destination_was_uninitialized),
        Some(true)
    );

    let destination_edit = layer_edit(&mut history, destination, "destination before");
    assert_eq!(
        history.validate_navigation(transfer, HistoryDirection::Undo),
        Err(HistoryNavigateError::CommandNotAtHead(transfer))
    );
    let Some(_) = history.navigate_edit(
        Some(destination),
        HistoryDirection::Undo,
        destination_edit,
        HistorySnapshot {
            value: "destination after".to_owned(),
            bytes: "destination after".len(),
        },
    ) else {
        panic!("the later destination edit should undo first");
    };
    assert_eq!(
        history.validate_navigation(transfer, HistoryDirection::Undo),
        Ok(())
    );
    assert_eq!(
        history.commit_navigation(transfer, HistoryDirection::Undo),
        Ok(())
    );
    for participant in [source, destination] {
        assert_eq!(
            history
                .top_step(Some(participant), HistoryDirection::Redo)
                .map(|step| step.command_id),
            Some(transfer)
        );
    }

    let replacement = layer_edit(&mut history, source, "new source edit");
    assert_eq!(
        history
            .top_step(Some(source), HistoryDirection::Undo)
            .map(|step| step.command_id),
        Some(replacement)
    );
    assert!(
        history
            .top_step(Some(source), HistoryDirection::Redo)
            .is_none()
    );
    assert!(
        history
            .top_step(Some(destination), HistoryDirection::Redo)
            .is_none()
    );
    assert!(history.payload::<TransferRecord>(transfer).is_none());
}

#[test]
fn successive_transfers_evict_oldest_once_and_keep_both_heads_coherent() {
    let source = scene_key(12, 1);
    let destination = scene_key(13, 1);
    let mut history = WorkspaceHistory::new(2, 16);

    let first = commit_transfer(&mut history, source, destination, false);
    let second = commit_transfer(&mut history, destination, source, false);
    let third = commit_transfer(&mut history, source, destination, false);

    assert!(history.transfer_payload(first).is_none());
    assert!(history.transfer_payload(second).is_some());
    assert!(history.transfer_payload(third).is_some());
    assert_eq!(history.entries.len(), 2);
    assert!(history.used_bytes() <= 16);
    for participant in [source, destination] {
        assert_eq!(
            history
                .top_step(Some(participant), HistoryDirection::Undo)
                .map(|step| step.command_id),
            Some(third)
        );
    }
    assert_eq!(
        history.validate_navigation(third, HistoryDirection::Undo),
        Ok(())
    );

    assert_eq!(
        history.commit_navigation(third, HistoryDirection::Undo),
        Ok(())
    );
    for participant in [source, destination] {
        assert_eq!(
            history
                .top_step(Some(participant), HistoryDirection::Redo)
                .map(|step| step.command_id),
            Some(third)
        );
        assert_eq!(
            history
                .top_step(Some(participant), HistoryDirection::Undo)
                .map(|step| step.command_id),
            Some(second)
        );
    }
    assert_eq!(
        history.validate_navigation(second, HistoryDirection::Undo),
        Ok(())
    );
}

#[test]
fn transfer_evicts_oldest_entries_when_only_the_byte_budget_is_full() {
    let source = scene_key(14, 1);
    let destination = scene_key(15, 1);
    let mut history = WorkspaceHistory::new(16, 3);
    let oldest = layer_edit(&mut history, source, "a");
    let retained_source_edit = layer_edit(&mut history, source, "b");
    let retained_destination_edit = layer_edit(&mut history, destination, "c");
    assert_eq!(history.used_bytes(), 3);

    let transfer = commit_transfer(&mut history, source, destination, false);

    assert!(history.payload::<String>(oldest).is_none());
    assert!(history.payload::<String>(retained_source_edit).is_some());
    assert!(
        history
            .payload::<String>(retained_destination_edit)
            .is_some()
    );
    assert_eq!(history.used_bytes(), 3);
    assert_eq!(history.entries.len(), 3);
    for participant in [source, destination] {
        assert_eq!(
            history
                .top_step(Some(participant), HistoryDirection::Undo)
                .map(|step| step.command_id),
            Some(transfer)
        );
    }
    assert_eq!(
        history.validate_navigation(transfer, HistoryDirection::Undo),
        Ok(())
    );
}

#[test]
fn discarding_a_prepared_transfer_does_not_apply_its_eviction_plan() {
    let source = scene_key(16, 1);
    let destination = scene_key(17, 1);
    let mut history = WorkspaceHistory::new(1, 4);
    let existing = layer_edit(&mut history, source, "a");
    let used_bytes = history.used_bytes();
    let transfer = match history.prepare_transfer(transfer_record(source, destination, false), 1) {
        Ok(id) => id,
        Err(error) => panic!("the pending transfer should fit after eviction: {error:?}"),
    };

    assert_eq!(history.used_bytes(), used_bytes + 1);
    assert_eq!(
        history
            .top_step(Some(source), HistoryDirection::Undo)
            .map(|step| step.command_id),
        Some(existing)
    );
    assert!(history.discard_pending(transfer));

    assert_eq!(history.used_bytes(), used_bytes);
    assert!(history.payload::<String>(existing).is_some());
    assert_eq!(
        history
            .top_step(Some(source), HistoryDirection::Undo)
            .map(|step| step.command_id),
        Some(existing)
    );
    assert!(
        history
            .top_step(Some(destination), HistoryDirection::Undo)
            .is_none()
    );
}

#[test]
fn prepare_transfer_rejects_same_scene_empty_layers_edit_session_and_disabled_journal() {
    let source = scene_key(18, 1);
    let destination = scene_key(19, 1);
    let mut history = WorkspaceHistory::new(16, 1024);

    assert_eq!(
        history.prepare_transfer(transfer_record(source, source, false), 1),
        Err(HistoryRecordError::SameSceneTransfer)
    );

    let mut without_layers = transfer_record(source, destination, false);
    without_layers.layers.clear();
    assert_eq!(
        history.prepare_transfer(without_layers, 1),
        Err(HistoryRecordError::EmptyTransfer)
    );

    let Some(_checkpoint) = history.begin_edit_checkpoint(Some(destination), Scene::new(), 1)
    else {
        panic!("checkpoint id should be available");
    };
    assert_eq!(
        history.prepare_transfer(transfer_record(source, destination, false), 1),
        Err(HistoryRecordError::EditSessionActive(destination))
    );

    let mut disabled = WorkspaceHistory::new(0, 1024);
    assert_eq!(
        disabled.prepare_transfer(transfer_record(source, destination, false), 1),
        Err(HistoryRecordError::BudgetExceeded)
    );
}

#[test]
fn commit_transfer_rechecks_the_edit_session_guard_after_prepare() {
    let source = scene_key(20, 1);
    let destination = scene_key(21, 1);
    let mut history = WorkspaceHistory::new(16, 1024);
    let id = match history.prepare_transfer(transfer_record(source, destination, false), 1) {
        Ok(id) => id,
        Err(error) => panic!("the transfer must be prepared: {error:?}"),
    };
    let Some(_checkpoint) = history.begin_edit_checkpoint(Some(source), Scene::new(), 1) else {
        panic!("checkpoint id should be available");
    };

    assert_eq!(
        history.commit_transfer(id),
        Err(HistoryRecordError::EditSessionActive(source))
    );
    assert!(history.discard_pending(id));
}

#[test]
fn auto_created_destination_redo_rekeys_to_a_fresh_scene_epoch() {
    let source = scene_key(6, 1);
    let removed_destination = scene_key(7, 2);
    let recreated_destination = scene_key(7, 3);
    let mut history = WorkspaceHistory::new(16, 1024);
    let transfer = commit_transfer(&mut history, source, removed_destination, true);
    assert_eq!(
        history.commit_navigation(transfer, HistoryDirection::Undo),
        Ok(())
    );
    assert_eq!(
        history.validate_destination_rekey(transfer, removed_destination, recreated_destination),
        Ok(())
    );
    assert_eq!(
        history.replace_destination_key(transfer, removed_destination, recreated_destination),
        Ok(())
    );
    let Some(record) = history.transfer_payload(transfer) else {
        panic!("transfer payload should still exist");
    };
    assert_eq!(record.destination, recreated_destination);
    assert_eq!(record.active_scene_after, recreated_destination);
    assert_eq!(
        history.validate_navigation(transfer, HistoryDirection::Redo),
        Ok(())
    );
    assert_eq!(
        history.commit_navigation(transfer, HistoryDirection::Redo),
        Ok(())
    );
}

#[test]
fn transfer_commit_keeps_undo_that_dropping_redo_made_room_for() {
    let source = scene_key(30, 1);
    let destination = scene_key(31, 1);
    let mut history = WorkspaceHistory::new(2, 1024);
    let older = layer_edit(&mut history, source, "older");
    let newer = layer_edit(&mut history, source, "newer");
    assert!(
        history
            .navigate_edit(
                Some(source),
                HistoryDirection::Undo,
                newer,
                HistorySnapshot {
                    value: "after".to_owned(),
                    bytes: "after".len(),
                },
            )
            .is_some()
    );
    assert_eq!(history.undo_len(Some(source)), 1);
    assert!(
        history
            .top_step(Some(source), HistoryDirection::Redo)
            .is_some()
    );

    commit_transfer(&mut history, source, destination, false);

    assert!(history.payload::<String>(older).is_some());
    assert_eq!(history.undo_len(Some(source)), 2);
}
