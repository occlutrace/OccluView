//! Workspace history tests: journal fixtures, retention limits, and transfer records.

#![allow(
    clippy::expect_used,
    reason = "History tests assert fixed journal fixtures and expected retention."
)]

use std::mem::size_of;
use std::path::PathBuf;

use occluview_core::test_support::simple_triangle_mesh;
use occluview_core::{Mesh, Scene, SceneMesh};

use super::{
    AutoCreatedDestination, HistoryDirection, HistoryNavigateError, HistoryPayload,
    HistoryRecordError, HistorySnapshot, HistoryStepKind, MemoryContribution, TransferRecord,
    TransferredLayer, WorkspaceHistory,
};
use crate::app::workspace::id::{PaneId, SceneKey};
use crate::app::workspace::layout::WorkspaceLayout;
use crate::edit_mode::MeshEditUndoSnapshot;

fn scene_key(id: u64, epoch: u64) -> SceneKey {
    match SceneKey::from_raw_for_test(id, epoch) {
        Some(key) => key,
        None => panic!("test scene identity must be nonzero"),
    }
}

impl HistoryPayload for String {
    fn memory_contribution(&self, declared_bytes: usize) -> MemoryContribution {
        MemoryContribution::from_exclusive(declared_bytes)
    }
}

impl HistoryPayload for &'static str {
    fn memory_contribution(&self, declared_bytes: usize) -> MemoryContribution {
        MemoryContribution::from_exclusive(declared_bytes)
    }
}

fn pane_id(id: u64) -> PaneId {
    match PaneId::from_raw_for_test(id) {
        Some(pane) => pane,
        None => panic!("test pane identity must be nonzero"),
    }
}

fn layer_edit(history: &mut WorkspaceHistory, scope: SceneKey, snapshot: &str) -> u64 {
    let layer_id = SceneMesh::new(Mesh::empty()).id();
    let snapshot = snapshot.to_owned();
    let bytes = snapshot.len();
    let Some(id) = history.push_pending_edit(
        Some(scope),
        HistoryStepKind::LayerEdit { layer_id },
        snapshot,
        bytes,
    ) else {
        panic!("test edit must fit in its history budget");
    };
    assert!(history.commit_pending_edit(id));
    id
}

fn workspace_layout() -> WorkspaceLayout {
    match WorkspaceLayout::side_by_side(pane_id(1), pane_id(2), 0.5) {
        Ok(layout) => layout,
        Err(error) => panic!("test panes must be distinct: {error:?}"),
    }
}

fn transfer_record(source: SceneKey, destination: SceneKey, auto_created: bool) -> TransferRecord {
    let pane = pane_id(2);
    let layout = workspace_layout();
    TransferRecord {
        source,
        destination,
        layers: vec![TransferredLayer {
            layer_id: SceneMesh::new(Mesh::empty()).id(),
            source_index: 0,
            destination_index: 0,
            source_path: Some(PathBuf::from("scan.stl")),
            source_hidden_stack_position: None,
            destination_hidden_stack_position: None,
        }],
        auto_created_destination: auto_created.then_some(AutoCreatedDestination {
            pane_id: pane,
            name: "Scan 2".to_owned(),
            previous_layout: WorkspaceLayout::single(pane_id(1)),
            previous_saved_split: None,
            layout_with_destination: layout,
            preserve_on_undo: false,
            retained_after_undo: false,
        }),
        destination_was_uninitialized: true,
        source_focused_layer_before: None,
        destination_focused_layer_before: None,
        active_scene_before: source,
        active_scene_after: destination,
    }
}

fn commit_transfer(
    history: &mut WorkspaceHistory,
    source: SceneKey,
    destination: SceneKey,
    auto_created: bool,
) -> u64 {
    let id = match history.prepare_transfer(transfer_record(source, destination, auto_created), 1) {
        Ok(id) => id,
        Err(error) => panic!("test transfer must be accepted: {error:?}"),
    };
    assert_eq!(history.commit_transfer(id), Ok(()));
    id
}

fn journal_kind() -> HistoryStepKind {
    HistoryStepKind::LayerEdit {
        layer_id: SceneMesh::new(Mesh::empty()).id(),
    }
}

fn commit_journal_edit(history: &mut WorkspaceHistory, value: &'static str, bytes: usize) {
    let command = history
        .push_pending_edit(None, journal_kind(), value, bytes)
        .expect("snapshot fits");
    assert!(history.commit_pending_edit(command));
}

fn navigate_journal(
    history: &mut WorkspaceHistory,
    direction: HistoryDirection,
    current: &'static str,
) -> Option<&'static str> {
    let command = history.top_step(None, direction)?.command_id;
    history.navigate_edit(
        None,
        direction,
        command,
        HistorySnapshot {
            value: current,
            bytes: 4,
        },
    )
}

#[test]
fn edit_checkpoint_limits_navigation_and_cancel_restores_prior_redo_only_in_its_scene() {
    let source = scene_key(1, 1);
    let neighbor = scene_key(2, 2);
    let mut history = WorkspaceHistory::new(16, 1024);
    let old_edit = layer_edit(&mut history, source, "before old edit");
    let _neighbor_old = layer_edit(&mut history, neighbor, "neighbor old");

    let Some(old_snapshot) = history.navigate_edit(
        Some(source),
        HistoryDirection::Undo,
        old_edit,
        HistorySnapshot {
            value: "after old edit".to_owned(),
            bytes: "after old edit".len(),
        },
    ) else {
        panic!("the committed edit should undo");
    };
    assert_eq!(old_snapshot, "before old edit");

    let Some(checkpoint) = history.begin_edit_checkpoint(Some(source), Scene::new(), 1) else {
        panic!("checkpoint ID should be available");
    };
    assert!(
        history
            .top_step(Some(source), HistoryDirection::Undo)
            .is_none()
    );
    assert!(
        history
            .top_step(Some(source), HistoryDirection::Redo)
            .is_none()
    );

    let session_edit = layer_edit(&mut history, source, "session baseline");
    let neighbor_edit = layer_edit(&mut history, neighbor, "neighbor later");
    assert_eq!(
        history
            .top_step(Some(source), HistoryDirection::Undo)
            .map(|step| step.command_id),
        Some(session_edit)
    );

    let baseline = history.cancel_edit_checkpoint(checkpoint);
    assert!(baseline.is_some());
    assert_eq!(
        history
            .top_step(Some(source), HistoryDirection::Redo)
            .map(|step| step.command_id),
        Some(old_edit)
    );
    assert_eq!(
        history
            .top_step(Some(neighbor), HistoryDirection::Undo)
            .map(|step| step.command_id),
        Some(neighbor_edit)
    );
    assert!(history.payload::<String>(session_edit).is_none());
}

#[test]
fn done_keeps_session_edits_undoable_and_releases_the_checkpoint_boundary() {
    let scene = scene_key(3, 1);
    let mut history = WorkspaceHistory::new(16, 1024);
    let previous = layer_edit(&mut history, scene, "previous");
    let Some(checkpoint) = history.begin_edit_checkpoint(Some(scene), Scene::new(), 1) else {
        panic!("checkpoint ID should be available");
    };
    let during_session = layer_edit(&mut history, scene, "during session");
    assert!(history.finish_edit_checkpoint(checkpoint));

    assert_eq!(
        history
            .top_step(Some(scene), HistoryDirection::Undo)
            .map(|step| step.command_id),
        Some(during_session)
    );
    let Some(_) = history.navigate_edit(
        Some(scene),
        HistoryDirection::Undo,
        during_session,
        HistorySnapshot {
            value: "after session edit".to_owned(),
            bytes: "after session edit".len(),
        },
    ) else {
        panic!("Done should leave the session edit undoable");
    };
    assert_eq!(
        history
            .top_step(Some(scene), HistoryDirection::Undo)
            .map(|step| step.command_id),
        Some(previous)
    );
}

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
fn full_history_admits_new_edit_and_expires_old_steps_only_after_success() {
    let scope = scene_key(10, 1);
    let mut history = WorkspaceHistory::new(1, 4);
    let existing = layer_edit(&mut history, scope, "old");
    let kind = HistoryStepKind::LayerEdit {
        layer_id: SceneMesh::new(Mesh::empty()).id(),
    };
    let failed = history
        .push_pending_edit(Some(scope), kind, String::from("large"), 5)
        .expect("admitted");
    assert!(history.payload::<String>(existing).is_some());
    assert!(history.discard_pending(failed));
    assert_eq!(history.used_bytes(), 3);
    let newest = history
        .push_pending_edit(Some(scope), kind, String::from("large"), 5)
        .expect("admitted");
    assert!(history.commit_pending_edit(newest));
    assert!(history.payload::<String>(existing).is_none());
    assert_eq!(
        history.payload::<String>(newest).map(String::as_str),
        Some("large")
    );
    let restored = history
        .navigate_edit(
            Some(scope),
            HistoryDirection::Undo,
            newest,
            HistorySnapshot {
                value: String::from("reverse is larger"),
                bytes: 17,
            },
        )
        .expect("oversized Undo remains reversible");
    assert_eq!(restored, "large");
    assert_eq!(
        history
            .top_step(Some(scope), HistoryDirection::Redo)
            .map(|step| step.command_id),
        Some(newest)
    );
}

#[test]
fn scene_snapshots_count_shared_mesh_allocations_once() {
    let scope = scene_key(10, 1);
    let layer = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    let mut history = WorkspaceHistory::new(usize::MAX, usize::MAX);
    let kind = HistoryStepKind::LayerEdit {
        layer_id: layer.id(),
    };
    let a = history
        .push_pending_edit(
            Some(scope),
            kind,
            MeshEditUndoSnapshot::Layer(layer.clone()),
            usize::MAX,
        )
        .expect("admitted");
    assert!(history.commit_pending_edit(a));
    let bytes = history.used_bytes();
    let b = history
        .push_pending_edit(
            Some(scope),
            kind,
            MeshEditUndoSnapshot::Layer(layer),
            usize::MAX,
        )
        .expect("admitted");
    assert!(history.commit_pending_edit(b));
    assert_eq!(history.used_bytes() - bytes, size_of::<SceneMesh>());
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
