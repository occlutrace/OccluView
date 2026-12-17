//! Shared Bridge Split test fixtures for scenes, inputs and results.

use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use glam::{Affine3A, Vec3};
use occluview_core::{Mesh, Scene, SceneMesh};
use occluview_mesh_edit::{BridgeSplitReport, BridgeSplitRequest, CoreBridgeSplitResult};

use super::job::{BridgeSplitJobInput, BridgeSplitJobOutput, BridgeSplitWorker};
use super::state::{BridgeSplitGuard, DEFAULT_BRIDGE_SPLIT_KERF_MM};
use super::{BridgeSplitController, BridgeSplitPose, BridgeSplitTarget};

pub(super) fn sample_scene() -> Scene {
    let mut scene = Scene::new();
    scene.add(sample_entry());
    scene
}

pub(super) fn sample_entry() -> SceneMesh {
    SceneMesh::new(sample_mesh())
}

pub(super) fn sample_target() -> BridgeSplitTarget {
    let scene = sample_scene();
    BridgeSplitTarget::capture(&scene.meshes()[0])
}

pub(super) fn sample_pose(radius_mm: f32) -> BridgeSplitPose {
    BridgeSplitPose {
        center: Vec3::new(1.0, 2.0, 3.0),
        normal: Vec3::Y,
        radius_mm,
    }
}

pub(super) fn planted_controller(entry: &SceneMesh) -> BridgeSplitController {
    let mut controller =
        BridgeSplitController::with_worker(BridgeSplitWorker::spawn_with_compute(|input| {
            Ok(sample_result(input.request.max_disc_radius_mm))
        }));
    controller.start(entry);
    assert!(
        controller.session_mut().plant(sample_pose(8.0)).is_some(),
        "a following session must plant the disc"
    );
    controller
}

pub(super) fn submit_scene_entry(
    controller: &mut BridgeSplitController,
    entry: &SceneMesh,
) -> bool {
    controller.submit_current_request(entry)
}

fn sample_guard(session_id: u64, generation: u64, target: BridgeSplitTarget) -> BridgeSplitGuard {
    BridgeSplitGuard {
        session_id,
        generation,
        target,
    }
}

pub(super) fn sample_input(
    session_id: u64,
    generation: u64,
    radius_mm: f32,
) -> BridgeSplitJobInput {
    BridgeSplitJobInput {
        mesh: Arc::new(sample_mesh()),
        transform: Affine3A::IDENTITY,
        request: BridgeSplitRequest {
            center: Vec3::ZERO,
            normal: Vec3::X,
            kerf_mm: DEFAULT_BRIDGE_SPLIT_KERF_MM,
            disc_radius_mm: radius_mm,
            max_disc_radius_mm: radius_mm,
        },
        guard: sample_guard(session_id, generation, sample_target()),
    }
}

pub(super) fn sample_mesh() -> Mesh {
    Mesh::empty()
}

pub(super) fn sample_result(disc_radius_mm: f32) -> CoreBridgeSplitResult {
    CoreBridgeSplitResult {
        part_a: sample_mesh(),
        part_b: sample_mesh(),
        report: BridgeSplitReport {
            disc_radius_mm,
            ..BridgeSplitReport::default()
        },
    }
}

/// Polls the controller until it reports progress or two seconds elapse; false on timeout.
pub(super) fn poll_controller_until(
    controller: &mut BridgeSplitController,
    live_target: Option<BridgeSplitTarget>,
) -> bool {
    let (wake_tx, wake_rx) = mpsc::channel();
    controller.worker_mut().set_wake(Arc::new(move || {
        let _ignored = wake_tx.send(());
    }));
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if controller.poll(live_target) {
            return true;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() || wake_rx.recv_timeout(remaining).is_err() {
            return false;
        }
    }
}

pub(super) fn poll_controller_until_job_started(
    controller: &mut BridgeSplitController,
    live_target: BridgeSplitTarget,
    started_rx: &mpsc::Receiver<BridgeSplitGuard>,
) -> Option<BridgeSplitGuard> {
    let deadline = Instant::now() + Duration::from_secs(2);
    let _ignored = controller.poll(Some(live_target));
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return None;
    }
    started_rx.recv_timeout(remaining).ok()
}

pub(super) fn poll_worker_until(worker: &mut BridgeSplitWorker) -> Vec<BridgeSplitJobOutput> {
    let (wake_tx, wake_rx) = mpsc::channel();
    worker.set_wake(Arc::new(move || {
        let _ignored = wake_tx.send(());
    }));
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let outputs = worker.poll();
        if !outputs.is_empty() {
            return outputs;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() || wake_rx.recv_timeout(remaining).is_err() {
            return Vec::new();
        }
    }
}
