//! White-box tests for the sculpt command queue and worker.
#![expect(clippy::float_cmp, reason = "tests compare exact dose times")]

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use glam::{Affine3A, DVec3, Vec3};

use occluview_core::test_support::{coarse_ridge_mesh, quad_mesh};
use occluview_core::{Mesh, Scene, SceneMesh};
use occluview_mesh_edit::mesh_edit_buffers_from_mesh;
use occluview_render::{PreparedSceneTopology, SculptFaceUpdate, SculptTopologyDelta};

use super::*;
use crate::edit_mode::{BusyFinish, EditModeCommand, EditModeController};
use crate::sculpt::kernel::BrushSession;
use crate::sculpt::tool::mean_uniform_scale;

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
    }
}

#[test]
fn dispatch_clock_doses_elapsed_time_once_and_survives_stroke_boundaries() {
    let start = Instant::now();
    let mut clock = DabDispatchClock::default();
    assert_eq!(
        clock.next_elapsed_ms(start),
        occluview_sculpt::DWELL_FULL_DOSE_MS,
        "the first dispatched dab reports the full dose window"
    );
    assert_eq!(
        clock.next_elapsed_ms(start + Duration::from_millis(30)),
        30.0,
        "the next dose is measured between dispatch starts"
    );
    // Finish and BreakPath do not advance the clock.
    assert_eq!(
        clock.next_elapsed_ms(start + Duration::from_millis(80)),
        50.0
    );
    assert_eq!(
        clock.next_elapsed_ms(start + Duration::from_millis(500)),
        occluview_sculpt::DWELL_FULL_DOSE_MS,
        "long kernel intervals are capped by the kernel dose window"
    );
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
    }
}

#[test]
fn poisoned_live_shadow_stops_worker_without_publishing_a_stale_update() {
    let worker = test_worker();
    let shadow = worker.shadow();
    let poison = thread::spawn(move || {
        let _guard = shadow.write().expect("shadow lock");
        panic!("test poison");
    });
    assert!(poison.join().is_err());

    let stroke = dab();
    assert!(worker.try_apply(stroke, BrushMode::Add));
    assert!(
        worker.wait_until_idle(Duration::from_secs(2)),
        "poisoned shadow did not stop the sculpt worker"
    );
    assert_eq!(worker.take_error(), Some(SculptFailure::ShadowPoisoned));
    assert!(worker.take_update().is_none());
    assert!(worker.take_completion().is_none());
}

#[test]
fn poisoned_worker_publication_is_reported_instead_of_retried_forever() {
    let worker = test_worker();
    worker.poison_publication_for_tests();

    assert!(worker.take_ordered_outputs().is_err());
    assert_eq!(
        worker.take_error(),
        Some(SculptFailure::WorkerStatePoisoned)
    );
}

#[test]
fn poisoned_command_queue_is_reported_to_the_worker_owner() {
    let error = Arc::new(Mutex::new(None));
    let queue = SculptCommandQueue::with_error(Arc::clone(&error));
    thread::scope(|scope| {
        let poison = scope.spawn(|| {
            let _guard = queue.state.lock().expect("queue lock");
            panic!("test poison");
        });
        assert!(poison.join().is_err());
    });
    queue.wake.notify_one();

    assert!(queue.next_command().is_none());
    assert_eq!(
        error.lock().expect("worker error").as_ref(),
        Some(&SculptFailure::WorkerStatePoisoned)
    );
}

#[test]
fn live_picker_follows_a_triangle_that_left_the_original_bvh_bounds() {
    let worker = test_worker();
    {
        let shadow = worker.shadow();
        let mut shadow = shadow.write().expect("live shadow");
        for vertex in &mut *shadow {
            vertex.position[0] += 10.0;
        }
    }
    worker.state.record_touched(vec![0, 1, 2, 3], vec![0, 1]);

    let (triangle, point, normal) = worker
        .pick_local_surface(Vec3::new(10.25, 0.25, 10.0), -Vec3::Z, |_| true)
        .expect("live publication available")
        .expect("the dirty live triangles must remain pickable");
    assert!(triangle < 2);
    assert!((point.x - 10.25).abs() < 1e-5);
    assert!((point.z).abs() < 1e-5);
    assert!(normal.is_finite() && normal.length_squared() > 0.0);
}

#[test]
fn touched_escalation_leaves_a_warm_pick_tree() {
    let worker = test_worker();
    worker
        .state
        .record_touched(Vec::new(), (0..=MAX_DYNAMIC_PICK_TRIANGLES).collect());
    let hit = worker
        .pick_local_surface(Vec3::new(0.25, 0.25, 10.0), -Vec3::Z, |_| true)
        .expect("live publication available");
    assert!(
        hit.is_some(),
        "the rebuilt pick tree must answer rays for the rest of the stroke"
    );
    assert!(
        worker
            .state
            .pick
            .read()
            .expect("pick state")
            .mesh
            .bvh_is_ready()
    );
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

#[test]
fn worker_accepts_two_ordered_strokes_without_repreparing() {
    let worker = test_worker();
    let stroke = dab();
    assert!(worker.try_apply(stroke, BrushMode::Add));
    assert!(worker.finish_stroke());
    assert!(worker.try_apply(stroke, BrushMode::Add));
    assert!(worker.finish_stroke());
    assert_eq!(wait_for_completions(&worker, 2), 2);
}

#[test]
fn rapid_strokes_keep_a_dab_after_each_finish_barrier() {
    let worker = test_worker();
    let stroke = dab();
    for _ in 0..4 {
        for _ in 0..32 {
            let _ = worker.try_apply(stroke, BrushMode::Add);
        }
        assert!(worker.finish_stroke());
    }
    assert_eq!(wait_for_completions(&worker, 4), 4);
}

#[test]
fn consuming_each_completion_does_not_disable_the_next_stroke() {
    let worker = test_worker();
    let stroke = dab();
    let mut committed = 0;
    for _ in 0..4 {
        for _ in 0..16 {
            let _ = worker.try_apply(stroke, BrushMode::Add);
        }
        assert!(worker.finish_stroke());
        let completion = wait_for_completion(&worker);
        assert!(
            completion.mesh.vertices().len() >= 4,
            "every stroke must commit a layer"
        );
        committed += 1;
    }
    assert_eq!(
        committed, 4,
        "consuming one completion must not disable the next stroke"
    );
}

#[test]
fn repeated_completions_survive_scene_and_edit_state_commit() {
    let worker = test_worker();
    let stroke = dab();
    let mesh = quad_mesh(Some("scene-commit-test")).expect("scene mesh");
    let entry = SceneMesh::new(mesh);
    let layer_id = entry.id();
    let mut scene = Scene::new();
    scene.add(entry);
    let mut edit_mode = EditModeController::new(8, 1_000_000);

    for _ in 0..4 {
        assert!(worker.try_apply(stroke, BrushMode::Add));
        assert!(worker.finish_stroke());
        let SculptCompletion { before, mesh, .. } = wait_for_completion(&worker);
        let current = scene
            .meshes()
            .iter()
            .find(|entry| entry.id() == layer_id)
            .expect("scene layer")
            .clone();
        let token = edit_mode
            .begin_layer_edit_with_snapshot(&current, before, EditModeCommand::Sculpt)
            .expect("edit state accepts the next completion");
        scene
            .meshes_mut()
            .iter_mut()
            .find(|entry| entry.id() == layer_id)
            .expect("scene layer")
            .mesh = Arc::clone(&mesh);
        edit_mode.sync_to_scene(&scene);
        assert_eq!(
            edit_mode.finish_layer_edit_success(token),
            BusyFinish::Applied
        );
    }
}

#[test]
fn a_densifying_stroke_publishes_local_rows_and_keeps_a_coarse_undo_baseline() {
    let mesh = coarse_ridge_mesh().expect("ridge mesh");
    let original_vertices = mesh.vertices().len();
    let original_triangles = mesh.triangle_count();
    let original_topology_id = mesh.topology_id();
    let worker = worker_for(&mesh);
    let stroke = ridge_stroke();
    assert!(worker.try_apply(stroke, BrushMode::Smooth));
    let delta = wait_for_topology_delta(&worker);
    let (live_vertices, live_indices) = worker.live_geometry().expect("live geometry");
    assert!(live_vertices.len() > original_vertices);
    assert!(live_indices.len() > mesh.indices().len());
    assert_eq!(delta.base_vertex_count, original_vertices);
    assert_eq!(delta.base_index_count, mesh.indices().len());
    assert!(!delta.appended_vertices.is_empty());
    assert!(!delta.face_updates.is_empty());
    assert!(worker.finish_stroke());
    let completion = wait_for_completion(&worker);

    assert!(completion.mesh.vertices().len() > original_vertices);
    assert!(completion.mesh.triangle_count() > original_triangles);
    assert_ne!(
        completion.mesh.topology_id(),
        original_topology_id,
        "a changed mesh must receive a new topology identity"
    );

    assert_eq!(completion.before.vertices().len(), original_vertices);
    assert_eq!(completion.before.triangle_count(), original_triangles);
    assert_eq!(completion.before.topology_id(), original_topology_id);
}

#[test]
fn second_ray_stroke_undo_baseline_matches_the_previous_add_commit() {
    let mesh = coarse_ridge_mesh().expect("ridge mesh");
    let worker = worker_for(&mesh);
    let mut add = ray_step(0.0, BrushMode::Add, 3.5, DabDose::FULL_DOSE);
    add.strength = 1.0;

    assert!(worker.try_apply_ray_step(add));
    let delta = wait_for_topology_delta(&worker);
    assert!(
        !delta.appended_vertices.is_empty(),
        "the first Add must exercise a topology-changing ray commit"
    );
    assert!(worker.finish_stroke());
    let first = wait_for_completion(&worker);
    assert!(first.mesh.vertices().len() > mesh.vertices().len());

    let mut next_add = ray_step(0.0, BrushMode::Add, 3.5, DabDose::FULL_DOSE);
    next_add.strength = 1.0;
    assert!(worker.try_apply_ray_step(next_add));
    assert!(worker.finish_stroke());
    let second = wait_for_completion(&worker);

    assert_eq!(
        second.before.vertices(),
        first.mesh.vertices(),
        "a later stroke's undo snapshot must preserve every committed vertex attribute"
    );
    assert_eq!(second.before.indices(), first.mesh.indices());
    assert_eq!(second.before.topology_id(), first.mesh.topology_id());
}

#[test]
fn a_densified_layer_is_still_pickable_so_the_next_stroke_can_land() {
    let mesh = coarse_ridge_mesh().expect("ridge mesh");
    let worker = worker_for(&mesh);
    let stroke = ridge_stroke();
    assert!(worker.try_apply(stroke, BrushMode::Smooth));
    let delta = wait_for_topology_delta(&worker);
    assert!(!delta.dirty_triangles.is_empty());
    assert!(
        worker
            .pick_local_surface(Vec3::new(0.0, 0.0, 20.0), -Vec3::Z, |_| true)
            .expect("live publication available")
            .is_some(),
        "the live remeshed sheet stays pickable"
    );

    assert!(worker.finish_stroke());
    let completion = wait_for_completion(&worker);
    assert!(completion.mesh.bvh_is_ready());
}

#[test]
fn a_topology_changing_dab_publishes_a_local_delta() {
    let worker = test_worker();
    assert!(worker.try_apply(dab(), BrushMode::Add));
    let delta = wait_for_topology_delta(&worker);
    assert!(
        !delta.appended_vertices.is_empty(),
        "the live remesh must append vertices in a facet coarser than the brush target"
    );
    assert!(!delta.face_updates.is_empty());
    assert!(worker.live_geometry().is_some());
    assert!(worker.finish_stroke());
    let completion = wait_for_completion(&worker);
    assert_ne!(
        completion.mesh.topology_id(),
        completion.before.topology_id(),
        "a topology change mints a new GPU buffer token"
    );
}

#[test]
fn a_pending_topology_delta_leaves_the_worker_token_frozen() {
    let worker = test_worker();
    let frozen = worker.topology_id;
    assert!(worker.try_apply(dab(), BrushMode::Add));
    let delta = wait_for_topology_delta(&worker);
    assert_eq!(
        worker.topology_id, frozen,
        "the UI owns the committed topology token"
    );
    assert_eq!(delta.base_vertex_count, 4);
    assert!(worker.live_geometry().expect("live geometry").0.len() > 4);
}

fn open_queued_stroke(worker: &SculptWorker) {
    let Ok(mut state) = worker.queue.state.lock() else {
        panic!("worker queue state");
    };
    state.next_stroke_id = state.next_stroke_id.wrapping_add(1);
    state.open_stroke = Some(state.next_stroke_id);
}

#[test]
fn terminal_finish_invariant_errors_stop_the_worker_command_loop() {
    let mut session = session_for(&quad_mesh(Some("worker-test")).expect("test mesh"));
    session.dirty_stroke = true;
    session.stroke_start_mesh = None;
    let worker = SculptWorker::spawn(session);
    open_queued_stroke(&worker);
    assert!(worker.finish_stroke(), "the finish marker is accepted");
    assert_eq!(
        wait_for_error(&worker),
        Some(SculptFailure::MissingUndoBaseline),
        "a stroke with no undo boundary must be reported, not committed"
    );
    assert_no_further_output(&worker);

    let mesh = quad_mesh(Some("worker-test")).expect("test mesh");
    let mut session = session_for(&mesh);
    session.dirty_stroke = true;
    session.stroke_start_mesh = Some(Arc::new(mesh.clone()));
    session.shadow = Arc::new(RwLock::new(vec![mesh.vertices()[0]]));
    let worker = SculptWorker::spawn(session);
    open_queued_stroke(&worker);
    assert!(worker.finish_stroke());
    assert_eq!(
        wait_for_error(&worker),
        Some(SculptFailure::VertexCountChanged),
        "a shadow with the wrong shape must be reported, not committed"
    );
    assert_no_further_output(&worker);
}

#[test]
fn finish_with_a_poisoned_pick_lock_publishes_no_completion_and_stops_the_worker() {
    let mesh = quad_mesh(Some("worker-test")).expect("test mesh");
    let mut session = session_for(&mesh);
    session.dirty_stroke = true;
    session.stroke_start_mesh = Some(Arc::new(mesh));
    let worker = SculptWorker::spawn(session);
    let pick = Arc::clone(&worker.state.pick);
    let poison = thread::spawn(move || {
        let _guard = pick.write().expect("pick lock");
        panic!("test poison");
    });
    assert!(poison.join().is_err());
    open_queued_stroke(&worker);
    assert!(worker.finish_stroke());
    assert_eq!(
        wait_for_error(&worker),
        Some(SculptFailure::WorkerStatePoisoned)
    );
    assert!(
        worker.take_completion().is_none(),
        "a poisoned pick state must not publish a completion"
    );
    assert_no_further_output(&worker);
}

#[test]
fn worker_passes_its_cancellation_token_into_the_kernel() {
    let mut worker = test_worker();
    let shadow = worker.shadow();
    let before = shadow.read().expect("the display shadow").clone();

    // Hold the shadow so the dab parks before the kernel.
    let held = shadow
        .write()
        .expect("the test holds the shadow write lock");
    assert!(worker.try_apply(dab(), BrushMode::Add));
    assert!(
        worker.wait_until_active(Duration::from_secs(2)),
        "the worker has to pick the dab up"
    );
    // Let the worker park on the held shadow.
    thread::sleep(Duration::from_millis(200));
    worker.state.stopping.store(true, Ordering::Release);
    drop(held);

    wait_for_worker_stop(&worker);
    let _ = worker.worker_thread.take().expect("worker thread").join();

    let after = shadow.read().expect("the display shadow").clone();
    assert_eq!(after.len(), before.len());
    assert!(
        after
            .iter()
            .zip(&before)
            .all(|(now, then)| now.position == then.position),
        "a dab cancelled inside the kernel must not patch the display shadow"
    );
    assert!(
        worker.take_update().is_none(),
        "and must publish no sparse update"
    );
    assert!(worker.take_completion().is_none());
}

#[test]
fn stopping_before_a_queued_dab_discards_the_command() {
    let worker = test_worker();
    let shadow = worker.shadow();
    let before = shadow.read().expect("the display shadow").clone();
    worker.state.stopping.store(true, Ordering::Release);
    assert!(worker.try_apply(dab(), BrushMode::Add));
    assert!(worker.wait_until_idle(Duration::from_secs(2)));
    wait_for_worker_stop(&worker);
    assert!(worker.take_error().is_none());
    assert!(worker.take_update().is_none());
    assert!(worker.take_completion().is_none());
    let after = shadow.read().expect("the display shadow").clone();
    assert_eq!(after.len(), before.len());
    assert!(
        after
            .iter()
            .zip(&before)
            .all(|(now, then)| now.position == then.position),
        "a command popped after the stop flag must not touch the display shadow"
    );
}

fn wait_for_error(worker: &SculptWorker) -> Option<SculptFailure> {
    let Ok(queue_state) = worker.queue.state.lock() else {
        return worker.take_error();
    };
    let _ = worker
        .queue
        .wake
        .wait_timeout_while(queue_state, Duration::from_secs(2), |_| {
            worker.state.error.lock().is_ok_and(|error| error.is_none())
        });
    worker.take_error()
}

fn assert_no_further_output(worker: &SculptWorker) {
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

fn wait_for_worker_stop(worker: &SculptWorker) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while worker
        .worker_thread
        .as_ref()
        .is_some_and(|thread| !thread.is_finished())
    {
        assert!(
            Instant::now() < deadline,
            "a terminal worker must have stopped"
        );
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
#[should_panic(expected = "a terminal worker must have stopped")]
fn terminal_output_guard_rejects_a_worker_that_is_only_idle() {
    let worker = test_worker();
    worker.set_queue_paused_for_tests(true);
    assert_no_further_output(&worker);
}

#[test]
fn malformed_topology_delta_is_rejected_before_publication() {
    let worker = test_worker();
    let before = worker.live_geometry().expect("base live geometry");
    worker.state.record_topology(SculptTopologyDelta {
        base_vertex_count: before.0.len(),
        appended_vertices: Vec::new(),
        updated_vertices: Vec::new(),
        base_index_count: before.1.len() + 3,
        live_index_count: before.1.len(),
        face_updates: Vec::new(),
        dirty_triangles: Vec::new(),
    });

    assert_eq!(
        worker.take_error(),
        Some(SculptFailure::ShadowShapeMismatch)
    );
    assert_eq!(
        worker.live_geometry().expect("geometry stays valid"),
        before
    );
    assert!(!worker.has_pending_topology_delta());
}

#[test]
fn a_rejected_face_update_leaves_pick_indices_unchanged() {
    let worker = test_worker();
    let before = worker.live_geometry().expect("base live geometry");
    worker.state.record_topology(SculptTopologyDelta {
        base_vertex_count: before.0.len(),
        appended_vertices: Vec::new(),
        updated_vertices: Vec::new(),
        base_index_count: before.1.len(),
        live_index_count: before.1.len(),
        face_updates: vec![SculptFaceUpdate {
            triangle: 0,
            indices: [
                0,
                1,
                u32::try_from(before.0.len()).expect("fixture index fits u32"),
            ],
        }],
        dirty_triangles: Vec::new(),
    });
    assert_eq!(worker.take_error(), Some(SculptFailure::InvalidVertexIndex));
    assert_eq!(
        worker.live_geometry().expect("geometry stays valid"),
        before
    );
}

#[test]
fn a_face_update_past_live_indices_is_rejected_before_publication() {
    let worker = test_worker();
    let before = worker.live_geometry().expect("base live geometry");
    worker.state.record_topology(SculptTopologyDelta {
        base_vertex_count: before.0.len(),
        appended_vertices: Vec::new(),
        updated_vertices: Vec::new(),
        base_index_count: before.1.len(),
        live_index_count: before.1.len(),
        face_updates: vec![SculptFaceUpdate {
            triangle: u32::try_from(before.1.len() / 3).expect("fixture triangle fits u32"),
            indices: [0, 1, 2],
        }],
        dirty_triangles: Vec::new(),
    });
    assert_eq!(
        worker.take_error(),
        Some(SculptFailure::ShadowShapeMismatch)
    );
    assert_eq!(
        worker.live_geometry().expect("geometry stays valid"),
        before
    );
    assert!(!worker.has_pending_topology_delta());
}

#[test]
fn worker_entry_converts_panics_to_a_visible_failure() {
    let worker = SculptWorker::spawn_panicking(session_for(
        &quad_mesh(Some("worker-test")).expect("test mesh"),
    ));

    assert!(worker.try_apply(dab(), BrushMode::Add));

    let failure = wait_for_error(&worker);
    assert!(
        matches!(failure, Some(SculptFailure::WorkerPanicked { ref message }) if !message.is_empty()),
        "a panicking worker body must latch a visible WorkerPanicked failure: {failure:?}"
    );
    assert!(
        worker.take_completion().is_none(),
        "a panicked worker publishes no completion"
    );
    assert!(
        worker.take_error().is_none(),
        "the failure is reported exactly once, not relatched forever"
    );
}

#[test]
fn wall_prime_rejects_non_finite_inputs_and_an_empty_budget() {
    let worker = test_worker();
    assert!(!worker.try_prime_wall_region(DVec3::new(f64::NAN, 0.0, 0.0), 1.0, 1));
    assert!(!worker.try_prime_wall_region(DVec3::ZERO, f64::INFINITY, 1));
    assert!(!worker.try_prime_wall_region(DVec3::ZERO, 0.0, 1));
    assert!(!worker.try_prime_wall_region(DVec3::ZERO, -1.0, 1));
    assert!(!worker.try_prime_wall_region(DVec3::ZERO, 1.0, 0));
}

#[test]
fn wall_prime_is_refused_while_a_stroke_is_open() {
    let worker = test_worker();
    assert!(worker.try_prime_wall_region(DVec3::ZERO, 1.0, 1));
    assert!(worker.wait_until_idle(Duration::from_secs(2)));
    assert!(worker.try_prime_wall_region(DVec3::ZERO, 1.0, 1));
    open_queued_stroke(&worker);
    assert!(
        !worker.try_prime_wall_region(DVec3::ZERO, 1.0, 1),
        "even a nearby repeat must not report success during an open stroke"
    );
}

#[test]
fn a_poisoned_pick_lock_leaves_geometry_revision_even() {
    let worker = test_worker();
    assert!(worker.try_apply(dab(), BrushMode::Add));
    assert!(worker.wait_until_idle(Duration::from_secs(2)));
    let pick = Arc::clone(&worker.state.pick);
    let poison = thread::spawn(move || {
        let _guard = pick.write().expect("pick lock");
        panic!("test poison");
    });
    assert!(poison.join().is_err());
    assert!(worker.finish_stroke());
    assert!(worker.wait_until_idle(Duration::from_secs(2)));
    assert_eq!(
        worker.take_error(),
        Some(SculptFailure::WorkerStatePoisoned)
    );
    assert!(
        worker
            .state
            .geometry_revision
            .load(Ordering::Acquire)
            .is_multiple_of(2)
    );
}

#[test]
fn a_poisoned_queue_lock_is_not_reported_as_idle() {
    let worker = test_worker();
    let queue = Arc::clone(&worker.queue);
    let poison = thread::spawn(move || {
        let _guard = queue.state.lock().expect("queue lock");
        panic!("test poison");
    });
    assert!(poison.join().is_err());
    assert!(
        !worker.queue.is_idle(),
        "an unreadable queue must never report itself idle"
    );
    assert_eq!(
        worker.take_error(),
        Some(SculptFailure::WorkerStatePoisoned)
    );
}

mod output_tests;

mod queue_tests;
