//! White-box tests for the sculpt command queue and worker.
#![expect(clippy::float_cmp, reason = "tests compare exact dose times")]

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use glam::{Affine3A, DVec3, Vec3};

use occluview_core::test_support::{coarse_ridge_mesh, quad_mesh};
use occluview_core::{Mesh, SceneMesh};
use occluview_mesh_edit::mesh_edit_buffers_from_mesh;
use occluview_render::{PreparedSceneTopology, SculptFaceUpdate, SculptTopologyDelta};

use super::*;
use crate::sculpt::kernel::BrushMode;
use crate::sculpt::kernel::BrushSession;
use crate::sculpt::kernel::test_support::{BrushStroke, DabDose};
use crate::sculpt::tool::SculptTip;
use crate::sculpt::tool::mean_uniform_scale;

mod output;
mod path;
mod queue;
mod strokes;
mod worker_state;

fn session_for(mesh: &Mesh) -> SculptSession {
    let entry = SceneMesh::new(mesh.clone());
    let layer_id = entry.id();
    mesh.warm_bvh();
    let brush = BrushSession::prepare(&mesh_edit_buffers_from_mesh(mesh)).expect("prepare");
    SculptSession {
        layer_id,
        topology_id: mesh.topology_id(),
        session: brush,
        base_mesh: Arc::new(mesh.clone()),
        shadow: Arc::new(RwLock::new(mesh.vertices().to_vec())),
        topology: PreparedSceneTopology::from_mesh(mesh),
        world_to_local: Affine3A::IDENTITY,
        local_per_world: mean_uniform_scale(&Affine3A::IDENTITY),
        dirty_stroke: false,
        topology_dirty_stroke: false,
        stroke_start_mesh: None,
        standby: crate::sculpt::tool::StandbyVertices::default(),
    }
}

fn worker_for(mesh: &Mesh) -> SculptWorker {
    SculptWorker::spawn(session_for(mesh))
}

fn test_worker() -> SculptWorker {
    worker_for(&quad_mesh(Some("worker-test")).expect("test mesh"))
}

fn ridge_stroke() -> BrushStroke {
    BrushStroke {
        center: [0.0, 0.0, 4.0],
        radius_mm: 3.5,
        strength: 1.0,
        view_dir: [0.0, 0.0, -1.0],
    }
}

fn dab() -> BrushStroke {
    BrushStroke {
        center: [0.0, 0.0, 0.0],
        radius_mm: 2.0,
        strength: 1.0,
        view_dir: [0.0, 0.0, -1.0],
    }
}

fn ray_step(x: f32, mode: BrushMode, radius_mm: f32, dose: DabDose) -> BrushRayStep {
    BrushRayStep {
        origin: [x, 0.0, 5.0],
        direction: [0.0, 0.0, -1.0],
        near_mm: 0.0,
        far_mm: 10.0,
        clip_plane: None,
        radius_mm,
        strength: 0.5,
        mode,
        tip: SculptTip::Ball,
        axis: None,
        hold: dose.hold,
        preserve_skirt: false,
        at_ms: test_support::next_test_input_ms(),
    }
}

fn wait_for_topology_delta(worker: &SculptWorker) -> SculptTopologyDelta {
    let deadline = Instant::now() + Duration::from_secs(2);
    let remaining = deadline.saturating_duration_since(Instant::now());
    assert!(
        worker.wait_until_idle(remaining),
        "the sculpt worker did not settle"
    );
    if let Ok(Some(delta)) = worker.try_take_topology_delta() {
        return delta;
    }
    panic!("the densifying dab never produced a topology delta");
}

fn wait_for_completions(worker: &SculptWorker, expected: usize) -> usize {
    let mut completed = 0;
    let deadline = Instant::now() + Duration::from_secs(2);
    while completed < expected {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        if worker.wait_take_completion(remaining).is_some() {
            completed += 1;
        } else {
            break;
        }
    }
    completed
}

fn wait_for_completion(worker: &SculptWorker) -> SculptCompletion {
    worker
        .wait_take_completion(Duration::from_secs(2))
        .expect("sculpt worker did not complete the stroke")
}

fn open_queued_stroke(worker: &SculptWorker) {
    let Ok(mut state) = worker.queue.state.lock() else {
        panic!("worker queue state");
    };
    state.next_stroke_id = state.next_stroke_id.wrapping_add(1);
    state.open_stroke = Some(state.next_stroke_id);
}

fn wait_for_error(worker: &SculptWorker) -> Option<SculptFailure> {
    let Ok(queue_state) = worker.queue.state.lock() else {
        return worker.take_error();
    };
    drop(
        worker
            .queue
            .wake
            .wait_timeout_while(queue_state, Duration::from_secs(2), |_| {
                worker.state.error.lock().is_ok_and(|error| error.is_none())
            }),
    );
    worker.take_error()
}

fn assert_no_further_output(worker: &mut SculptWorker) {
    assert!(
        worker.wait_until_idle(Duration::from_secs(2)),
        "the failed worker did not become idle"
    );
    wait_for_worker_stop(worker);
    assert!(worker.try_apply(dab(), BrushMode::Add));
    assert!(worker.finish_stroke());
    assert!(
        worker.take_completion().is_none(),
        "a stopped worker must consume no later command"
    );
    assert!(worker.take_update().is_none());
}

fn wait_for_worker_stop(worker: &mut SculptWorker) {
    let handle = worker.worker_thread.take().expect("worker thread");
    let (finished_tx, finished_rx) = std::sync::mpsc::channel();
    drop(thread::spawn(move || {
        drop(handle.join());
        let _ignored = finished_tx.send(());
    }));
    assert!(
        finished_rx.recv_timeout(Duration::from_secs(2)).is_ok(),
        "a terminal worker must have stopped"
    );
}
