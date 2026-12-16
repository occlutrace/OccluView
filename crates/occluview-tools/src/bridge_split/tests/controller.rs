//! Bridge Split controller tests: submits share the snapshot taken by `start`,
//! a restart replaces it, and canceled or restarted sessions reject stale results.

use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use glam::{Affine3A, Vec3};
use occluview_core::{Mesh, SceneMesh, Vertex};

use super::super::job::{BridgeSplitJobOutput, BridgeSplitWorker};
use super::super::state::{BridgeSplitGuard, next_nonzero_session_id};
use super::super::test_fixtures::{
    planted_controller, poll_controller_until, poll_controller_until_job_started, sample_entry,
    sample_mesh, sample_pose, sample_result, submit_scene_entry,
};
use super::super::{BridgeSplitController, BridgeSplitMode, BridgeSplitTarget};

#[test]
fn submits_share_snapshot_until_direct_restart_replaces_it() {
    let timeout = Duration::from_secs(5);
    let entry = sample_entry();
    let other_entry = sample_entry();
    let target = BridgeSplitTarget::capture(&entry);
    let (started_tx, started_rx) = mpsc::channel::<Arc<Mesh>>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let release_rx = Arc::new(Mutex::new(release_rx));
    let mut controller =
        BridgeSplitController::with_worker(BridgeSplitWorker::spawn_with_compute({
            let release_rx = Arc::clone(&release_rx);
            move |input| {
                drop(started_tx.send(Arc::clone(&input.mesh)));
                if let Ok(receiver) = release_rx.lock() {
                    let _ignored = receiver.recv();
                }
                Ok(sample_result(input.request.max_disc_radius_mm))
            }
        }));
    controller.start(&entry);
    assert!(
        controller.session_mut().plant(sample_pose(8.0)).is_some(),
        "a following session must plant the disc"
    );

    assert!(submit_scene_entry(&mut controller, &entry));
    let first_snapshot = started_rx.recv_timeout(timeout);
    assert!(release_tx.send(()).is_ok());
    assert!(poll_controller_until(&mut controller, Some(target)));

    assert!(
        controller
            .session_mut()
            .update_pose(sample_pose(9.0))
            .is_some(),
        "a planted session must accept a new pose"
    );
    assert!(submit_scene_entry(&mut controller, &entry));
    let second_snapshot = started_rx.recv_timeout(timeout);
    assert!(matches!(
        (&first_snapshot, &second_snapshot),
        (Ok(first), Ok(second)) if Arc::ptr_eq(first, second)
    ));

    assert!(release_tx.send(()).is_ok());
    assert!(poll_controller_until(&mut controller, Some(target)));

    controller.start(&other_entry);
    assert!(
        controller.session_mut().plant(sample_pose(10.0)).is_some(),
        "a following session must plant the disc"
    );
    assert!(submit_scene_entry(&mut controller, &other_entry));
    // A restart on a different layer must submit the new layer's mesh.
    let restarted_snapshot = started_rx.recv_timeout(timeout);
    assert!(matches!(
        &restarted_snapshot,
        Ok(restarted)
            if Arc::ptr_eq(restarted, &other_entry.mesh)
                && !Arc::ptr_eq(&other_entry.mesh, &entry.mesh)
    ));

    assert!(release_tx.send(()).is_ok());
    assert!(poll_controller_until(
        &mut controller,
        Some(BridgeSplitTarget::capture(&other_entry))
    ));
}

#[test]
fn cancel_drops_pending_and_product_visible_state() {
    let entry = sample_entry();
    let target = BridgeSplitTarget::capture(&entry);
    let mut controller = BridgeSplitController::default();
    controller.start(&entry);
    let Some(guard) = controller.session_mut().plant(sample_pose(8.0)) else {
        panic!("a following session must plant the disc");
    };
    assert!(controller.session_mut().apply_job_output(
        Some(target),
        BridgeSplitJobOutput {
            guard,
            result: Ok(sample_result(8.0)),
        },
    ));
    assert!(controller.session().can_apply());

    controller.cancel();
    let session = controller.session();

    assert_eq!(session.mode(), BridgeSplitMode::Off);
    assert!(session.target().is_none());
    assert!(session.pose().is_none());
    assert!(session.preview().is_none());
    assert!(session.failure().is_none());
    assert!(!session.can_apply());
}

struct BlockingBridgeSplit {
    controller: BridgeSplitController,
    started_rx: mpsc::Receiver<BridgeSplitGuard>,
    snapshot_rx: mpsc::Receiver<Arc<Mesh>>,
    release_tx: mpsc::Sender<()>,
}

fn blocking_bridge_split() -> BlockingBridgeSplit {
    let (started_tx, started_rx) = mpsc::channel::<BridgeSplitGuard>();
    let (snapshot_tx, snapshot_rx) = mpsc::channel::<Arc<Mesh>>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let release_rx = Arc::new(Mutex::new(release_rx));
    let controller = BridgeSplitController::with_worker(BridgeSplitWorker::spawn_with_compute({
        let release_rx = Arc::clone(&release_rx);
        move |input| {
            let _ignored = started_tx.send(input.guard);
            drop(snapshot_tx.send(Arc::clone(&input.mesh)));
            if let Ok(receiver) = release_rx.lock() {
                let _ignored = receiver.recv();
            }
            Ok(sample_result(input.request.max_disc_radius_mm))
        }
    }));
    BlockingBridgeSplit {
        controller,
        started_rx,
        snapshot_rx,
        release_tx,
    }
}

fn snapshot_reference_count(snapshot: &Result<Arc<Mesh>, mpsc::RecvTimeoutError>) -> Option<usize> {
    let count = snapshot.as_ref().ok().map(Arc::strong_count);
    assert!(matches!(count, Some(count) if count >= 3));
    count
}

fn assert_cancel_releases_snapshot(
    snapshot: &Result<Arc<Mesh>, mpsc::RecvTimeoutError>,
    references_before_cancel: Option<usize>,
) {
    assert_eq!(
        snapshot
            .as_ref()
            .ok()
            .map(|snapshot| Arc::strong_count(snapshot).saturating_add(1)),
        references_before_cancel
    );
}

fn assert_restarted_session(prior_guard: BridgeSplitGuard, latest_guard: BridgeSplitGuard) {
    assert_eq!(prior_guard.generation, latest_guard.generation);
    assert_eq!(
        latest_guard.session_id,
        next_nonzero_session_id(prior_guard.session_id)
    );
}

fn assert_snapshot_is_entry_mesh(
    snapshot: &Result<Arc<Mesh>, mpsc::RecvTimeoutError>,
    entry: &SceneMesh,
) {
    assert!(matches!(
        snapshot,
        Ok(latest) if Arc::ptr_eq(latest, &entry.mesh)
    ));
}

fn assert_planted_pending(controller: &BridgeSplitController) {
    assert_eq!(controller.session().mode(), BridgeSplitMode::PlantedPending);
    assert!(controller.session().preview().is_none());
    assert!(!controller.session().can_apply());
}

fn assert_planted_ready(controller: &BridgeSplitController) {
    assert_eq!(controller.session().mode(), BridgeSplitMode::PlantedReady);
    assert!(controller.session().can_apply());
}

#[test]
fn cancel_restart_same_target_rejects_prior_session_result() {
    let timeout = Duration::from_secs(5);
    let entry = sample_entry();
    let target = BridgeSplitTarget::capture(&entry);
    let BlockingBridgeSplit {
        mut controller,
        started_rx,
        snapshot_rx,
        release_tx,
    } = blocking_bridge_split();

    controller.start(&entry);
    let Some(prior_guard) = controller.session_mut().plant(sample_pose(8.0)) else {
        panic!("a following session must plant the disc");
    };
    assert!(controller.submit_current_request(&entry));
    assert_eq!(started_rx.recv_timeout(timeout), Ok(prior_guard));
    let prior_snapshot = snapshot_rx.recv_timeout(timeout);
    // `cancel` releases the controller's handle on the mesh and nothing else:
    // the count after plus that one handle equals the count before.
    let references_before_cancel = snapshot_reference_count(&prior_snapshot);

    controller.cancel();
    assert_cancel_releases_snapshot(&prior_snapshot, references_before_cancel);
    controller.start(&entry);
    let Some(latest_guard) = controller.session_mut().plant(sample_pose(12.0)) else {
        panic!("a following session must plant the disc");
    };
    assert_restarted_session(prior_guard, latest_guard);
    assert!(controller.submit_current_request(&entry));

    assert!(release_tx.send(()).is_ok());
    assert_eq!(
        poll_controller_until_job_started(&mut controller, target, &started_rx),
        Some(latest_guard)
    );
    let latest_snapshot = snapshot_rx.recv_timeout(timeout);
    assert_snapshot_is_entry_mesh(&latest_snapshot, &entry);
    assert_planted_pending(&controller);

    assert!(release_tx.send(()).is_ok());
    assert!(poll_controller_until(&mut controller, Some(target)));
    assert_planted_ready(&controller);
}

#[test]
fn submit_rejects_wrong_layer_even_with_matching_mesh_and_transform() {
    let entry = sample_entry();
    let mut controller = planted_controller(&entry);
    let wrong_layer = SceneMesh::new(entry.mesh.clone()).with_transform(entry.transform);
    assert_ne!(wrong_layer.id(), entry.id());
    assert_eq!(wrong_layer.mesh.topology_id(), entry.mesh.topology_id());
    assert_eq!(wrong_layer.transform, entry.transform);

    assert!(!submit_scene_entry(&mut controller, &wrong_layer));
}

#[test]
fn submit_rejects_wrong_topology_on_same_layer() {
    let entry = sample_entry();
    let mut controller = planted_controller(&entry);
    let mut wrong_topology = entry.clone();
    wrong_topology.mesh = Arc::new(sample_mesh());
    assert_eq!(wrong_topology.id(), entry.id());
    assert_ne!(wrong_topology.mesh.topology_id(), entry.mesh.topology_id());
    assert_eq!(wrong_topology.transform, entry.transform);

    assert!(!submit_scene_entry(&mut controller, &wrong_topology));
}

#[test]
fn submit_and_result_reject_position_edits_with_unchanged_topology() {
    let Ok(mesh) = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::Y),
        ],
        vec![0, 1, 2],
    ) else {
        panic!("missing triangle fixture");
    };
    let entry = SceneMesh::new(mesh);
    let mut controller = planted_controller(&entry);
    let Some(guard) = controller.session().current_guard() else {
        panic!("planted session must have a guard");
    };
    let mut vertices = entry.mesh.vertices().to_vec();
    vertices[0].position[2] += 0.5;
    let Some(sculpted) = entry.mesh.with_sculpted_vertices(vertices) else {
        panic!("position-only edit must preserve vertex count");
    };
    assert_eq!(sculpted.topology_id(), entry.mesh.topology_id());
    let mut changed = entry.clone();
    changed.mesh = Arc::new(sculpted);

    assert!(!submit_scene_entry(&mut controller, &changed));
    assert!(!controller.session_mut().apply_job_output(
        Some(BridgeSplitTarget::capture(&changed)),
        BridgeSplitJobOutput {
            guard,
            result: Ok(sample_result(8.0)),
        },
    ));
    assert!(!controller.session().can_apply());
}

#[test]
fn submit_rejects_wrong_transform_on_same_layer_and_topology() {
    let entry = sample_entry();
    let mut controller = planted_controller(&entry);
    let wrong_transform = entry
        .clone()
        .with_transform(Affine3A::from_translation(Vec3::new(1.0, 0.0, 0.0)));
    assert_eq!(wrong_transform.id(), entry.id());
    assert_eq!(wrong_transform.mesh.topology_id(), entry.mesh.topology_id());
    assert_ne!(wrong_transform.transform, entry.transform);

    assert!(!submit_scene_entry(&mut controller, &wrong_transform));
}
