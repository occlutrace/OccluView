use super::*;

#[test]
fn closing_a_participant_discards_transfer_prefix_but_keeps_later_neighbor_work() {
    let closed_scene = scene_key(8, 1);
    let survivor = scene_key(9, 1);
    let mut history = WorkspaceHistory::new(16, 1024);
    let transfer = commit_transfer(&mut history, closed_scene, survivor, false);
    let later_edit = layer_edit(&mut history, survivor, "independent later edit");

    history.close_scope(Some(closed_scene));
    assert!(matches!(
        history.validate_navigation(transfer, HistoryDirection::Undo),
        Err(HistoryNavigateError::UnknownCommand(_))
    ));
    assert_eq!(
        history
            .top_step(Some(survivor), HistoryDirection::Undo)
            .map(|step| step.command_id),
        Some(later_edit)
    );
}

/// The shared mesh counts once; only the snapshot's metadata is added.
#[test]
fn a_checkpoint_and_a_committed_snapshot_share_one_mesh_allocation() {
    let scope = scene_key(11, 1);
    let layer = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    let mut baseline = Scene::new();
    baseline.add(layer.clone());

    let mut history = WorkspaceHistory::new(usize::MAX, usize::MAX);
    let Some(_checkpoint) = history.begin_edit_checkpoint(Some(scope), baseline, 1) else {
        panic!("checkpoint id should be available");
    };
    let bytes = history.used_bytes();

    let command = history
        .push_pending_edit(
            Some(scope),
            HistoryStepKind::LayerEdit {
                layer_id: layer.id(),
            },
            MeshEditUndoSnapshot::Layer(layer),
            usize::MAX,
        )
        .expect("the snapshot shares the checkpoint's mesh");
    assert!(history.commit_pending_edit(command));
    assert_eq!(
        history.used_bytes() - bytes,
        size_of::<SceneMesh>(),
        "the shared mesh is counted once across the checkpoint and the command"
    );
}

#[test]
fn workspace_journal_bounds_count_and_bytes_across_undo_redo() {
    let mut history = WorkspaceHistory::new(2, 12);
    for value in ["a", "b", "c"] {
        commit_journal_edit(&mut history, value, 4);
    }
    assert_eq!(history.undo_len(None), 2);
    assert_eq!(history.used_bytes(), 8);
    assert_eq!(
        navigate_journal(&mut history, HistoryDirection::Undo, "current"),
        Some("c")
    );
    assert_eq!(history.used_bytes(), 8);
    assert_eq!(
        navigate_journal(&mut history, HistoryDirection::Redo, "after-undo"),
        Some("current")
    );
    commit_journal_edit(&mut history, "new", 4);
    assert!(history.top_step(None, HistoryDirection::Redo).is_none());
    let oversized = history
        .push_pending_edit(None, journal_kind(), "too-large", 13)
        .expect("admission is not budget-checked");
    assert!(history.discard_pending(oversized));
    assert_eq!(history.undo_len(None), 2);
    assert_eq!(history.used_bytes(), 8);
    history.clear_scope(None);
    assert!(history.top_step(None, HistoryDirection::Undo).is_none());
    assert!(history.top_step(None, HistoryDirection::Redo).is_none());
    assert_eq!(history.used_bytes(), 0);
}

#[test]
fn workspace_journal_noop_preserves_redo_history() {
    let mut history = WorkspaceHistory::new(8, 4096);
    commit_journal_edit(&mut history, "before-edit", 4);
    assert_eq!(
        navigate_journal(&mut history, HistoryDirection::Undo, "after-edit"),
        Some("before-edit")
    );
    let pending = history
        .push_pending_edit(None, journal_kind(), "before-noop", 4)
        .expect("snapshot fits");
    assert!(history.discard_pending(pending));
    assert_eq!(
        navigate_journal(&mut history, HistoryDirection::Redo, "current"),
        Some("after-edit")
    );
}

#[test]
fn workspace_journal_committed_edit_clears_redo() {
    let mut history = WorkspaceHistory::new(8, 4096);
    commit_journal_edit(&mut history, "before-edit", 4);
    assert_eq!(
        navigate_journal(&mut history, HistoryDirection::Undo, "after-edit"),
        Some("before-edit")
    );
    assert!(history.top_step(None, HistoryDirection::Redo).is_some());
    commit_journal_edit(&mut history, "before-real-edit", 4);
    assert!(history.top_step(None, HistoryDirection::Redo).is_none());
}

#[test]
fn constrain_limits_to_zero_count_evicts_committed_commands() {
    let scope = scene_key(22, 1);
    let mut history = WorkspaceHistory::new(4, 1024);
    let edit = layer_edit(&mut history, scope, "committed");
    history.constrain_limits(0, 1024);
    assert!(history.payload::<String>(edit).is_none());
    assert_eq!(history.used_bytes(), 0);
}
