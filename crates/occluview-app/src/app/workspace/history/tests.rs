//! Workspace history tests: journal fixtures, retention limits, and transfer records.

#![allow(
    clippy::expect_used,
    reason = "History tests assert fixed journal fixtures and expected retention."
)]

use std::mem::size_of;
use std::path::PathBuf;

use occluview_core::test_support::simple_triangle_mesh;
use occluview_core::{Mesh, MeshTexture, Scene, SceneMesh};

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

mod transfer_records;

mod journal;

#[test]
fn shared_texture_counts_once_in_history_bytes() {
    let scope = scene_key(10, 1);
    let texture_bytes = 32 * 32 * 4;
    let mut mesh = Mesh::empty();
    mesh.set_texture(MeshTexture::new(32, 32, vec![0; texture_bytes]));
    let copy = mesh.clone();
    let first = SceneMesh::new(mesh);
    let second = SceneMesh::new(copy);
    assert!(
        std::ptr::eq(
            first.mesh.texture().expect("texture").rgba().as_ptr(),
            second.mesh.texture().expect("texture").rgba().as_ptr()
        ),
        "Mesh::clone shares the texture pixel buffer"
    );
    let mut history = WorkspaceHistory::new(usize::MAX, usize::MAX);
    let a = history
        .push_pending_edit(
            Some(scope),
            HistoryStepKind::LayerEdit {
                layer_id: first.id(),
            },
            MeshEditUndoSnapshot::Layer(first),
            usize::MAX,
        )
        .expect("admitted");
    assert!(history.commit_pending_edit(a));
    let bytes = history.used_bytes();
    let b = history
        .push_pending_edit(
            Some(scope),
            HistoryStepKind::LayerEdit {
                layer_id: second.id(),
            },
            MeshEditUndoSnapshot::Layer(second),
            usize::MAX,
        )
        .expect("admitted");
    assert!(history.commit_pending_edit(b));
    assert_eq!(
        history.used_bytes() - bytes,
        size_of::<SceneMesh>() + size_of::<Mesh>() + 2 * size_of::<usize>(),
        "the second snapshot allocates only its Arc<Mesh> wrapper; the shared texture pixels count once"
    );
}
