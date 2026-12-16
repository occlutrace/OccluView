//! Shared Bridge Split test fixtures for scenes, inputs and results.

use std::sync::{Arc, mpsc};
use std::time::Duration;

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

/// Polls the controller every 10 ms for up to 100 tries; false if it never
/// reports progress.
pub(super) fn poll_controller_until(
    controller: &mut BridgeSplitController,
    live_target: Option<BridgeSplitTarget>,
) -> bool {
    for _ in 0..100 {
        if controller.poll(live_target) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

pub(super) fn poll_controller_until_job_started(
    controller: &mut BridgeSplitController,
    live_target: BridgeSplitTarget,
    started_rx: &mpsc::Receiver<BridgeSplitGuard>,
) -> Option<BridgeSplitGuard> {
    for _ in 0..100 {
        let _ = controller.poll(Some(live_target));
        match started_rx.try_recv() {
            Ok(guard) => return Some(guard),
            Err(mpsc::TryRecvError::Disconnected) => return None,
            Err(mpsc::TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    None
}

pub(super) fn poll_worker_until(worker: &mut BridgeSplitWorker) -> Vec<BridgeSplitJobOutput> {
    for _ in 0..100 {
        let outputs = worker.poll();
        if !outputs.is_empty() {
            return outputs;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Vec::new()
}
