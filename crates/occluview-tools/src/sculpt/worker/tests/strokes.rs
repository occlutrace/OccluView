//! Sculpt worker stroke ordering, topology deltas and cancellation tests.

use super::*;
use crate::sculpt::kernel::test_support::DabDose;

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

#[test]
fn terminal_finish_invariant_errors_stop_the_worker_command_loop() {
    let mut session = session_for(&quad_mesh(Some("worker-test")).expect("test mesh"));
    session.dirty_stroke = true;
    session.stroke_start_mesh = None;
    let mut worker = SculptWorker::spawn(session);
    open_queued_stroke(&worker);
    assert!(worker.finish_stroke(), "the finish marker is accepted");
    assert_eq!(
        wait_for_error(&worker),
        Some(SculptFailure::MissingUndoBaseline),
        "a stroke with no undo boundary must be reported, not committed"
    );
    assert_no_further_output(&mut worker);

    let mesh = quad_mesh(Some("worker-test")).expect("test mesh");
    let mut session = session_for(&mesh);
    session.dirty_stroke = true;
    session.stroke_start_mesh = Some(Arc::new(mesh.clone()));
    session.shadow = Arc::new(RwLock::new(vec![mesh.vertices()[0]]));
    let mut worker = SculptWorker::spawn(session);
    open_queued_stroke(&worker);
    assert!(worker.finish_stroke());
    assert_eq!(
        wait_for_error(&worker),
        Some(SculptFailure::VertexCountChanged),
        "a shadow with the wrong shape must be reported, not committed"
    );
    assert_no_further_output(&mut worker);
}

#[test]
fn finish_with_a_poisoned_pick_lock_publishes_no_completion_and_stops_the_worker() {
    let mesh = quad_mesh(Some("worker-test")).expect("test mesh");
    let mut session = session_for(&mesh);
    session.dirty_stroke = true;
    session.stroke_start_mesh = Some(Arc::new(mesh));
    let mut worker = SculptWorker::spawn(session);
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
    assert_no_further_output(&mut worker);
}

#[test]
fn worker_passes_its_cancellation_token_into_the_kernel() {
    let mesh = quad_mesh(Some("worker-test")).expect("test mesh");
    let shadow = Arc::new(RwLock::new(mesh.vertices().to_vec()));
    let mut session = session_for(&mesh);
    session.shadow = Arc::clone(&shadow);
    let before = shadow.read().expect("the display shadow").clone();
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let mut worker = SculptWorker::spawn_for_tests_with_geometry_hook(session, move || {
        entered_tx.send(()).expect("signal geometry entry");
        release_rx
            .recv()
            .expect("wait for cancellation before kernel");
    });

    assert!(worker.try_apply(dab(), BrushMode::Add));
    entered_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("the worker must reach the geometry update");
    worker.state.stopping.store(true, Ordering::Release);
    release_tx
        .send(())
        .expect("release the worker into the kernel");

    wait_for_worker_stop(&mut worker);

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
    let mut worker = test_worker();
    let shadow = worker.shadow();
    let before = shadow.read().expect("the display shadow").clone();
    worker.state.stopping.store(true, Ordering::Release);
    assert!(worker.try_apply(dab(), BrushMode::Add));
    assert!(worker.wait_until_idle(Duration::from_secs(2)));
    wait_for_worker_stop(&mut worker);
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

#[test]
fn a_no_op_finish_does_not_strand_the_uncommitted_flag() {
    let mesh = quad_mesh(Some("no-op-finish")).expect("test mesh");
    let worker = SculptWorker::spawn_for_tests(session_for(&mesh));
    worker.set_queue_paused_for_tests(true);
    assert!(
        worker.wait_until_paused_for_tests(Duration::from_secs(2)),
        "the test worker must hold commands while paused"
    );
    assert!(worker.try_apply(dab(), BrushMode::Add));
    assert!(worker.finish_stroke());
    assert!(worker.try_apply_ray_step(ray_step(1000.0, BrushMode::Add, 1.0, DabDose::dwell(0.0))));
    assert!(worker.finish_stroke());
    worker.set_queue_paused_for_tests(false);
    assert!(
        worker.wait_until_idle(Duration::from_secs(2)),
        "both queued strokes must drain"
    );
    let completion = wait_for_completion(&worker);
    worker.mark_geometry_committed(completion.geometry_revision);
    assert!(
        !worker.has_uncommitted_geometry(),
        "a no-op stroke must not prevent the completed stroke's commit from clearing the flag"
    );
}

/// A tree built from scratch over the same mesh is the ground truth for the committed one.
fn assert_picks_like_a_fresh_tree(mesh: &Mesh) {
    let fresh = mesh
        .with_sculpted_vertices_uncached(mesh.vertices().to_vec())
        .expect("same vertex count");
    fresh.warm_bvh();
    let pick = |mesh: &Mesh, origin: Vec3| {
        mesh.pick_ray_local_with_vertices(
            occluview_core::LiveRayPick::new(mesh.vertices(), &[], origin, Vec3::NEG_Z),
            |_| true,
        )
        .map(|(_, point)| point.to_array().map(f32::to_bits))
    };
    let bbox = mesh.bbox();
    let mut hits = 0;
    for column in 0..=40 {
        for row in 0..=40 {
            let at = Vec3::new(column as f32, row as f32, 0.0) / 40.0;
            let origin = bbox.min + (bbox.max - bbox.min) * at;
            let origin = origin.with_z(bbox.max.z + 1.0);
            let expected = pick(&fresh, origin);
            assert_eq!(pick(mesh, origin), expected, "ray from {origin}");
            hits += usize::from(expected.is_some());
        }
    }
    assert!(hits > 0, "the rays have to hit the mesh");
}

#[test]
fn committed_meshes_keep_an_exact_tree_and_serve_as_the_next_baseline() {
    for keep_edges in [false, true] {
        let mesh = coarse_ridge_mesh().expect("ridge mesh");
        let mut session = session_for(&mesh);
        if keep_edges {
            session.session.keep_edges();
        }
        let worker = SculptWorker::spawn(session);
        let mut previous: Option<Arc<Mesh>> = None;
        for _ in 0..3 {
            assert!(worker.try_apply(ridge_stroke(), BrushMode::Add));
            assert!(worker.finish_stroke());
            let completion = wait_for_completion(&worker);
            if let Some(previous) = &previous {
                assert!(
                    Arc::ptr_eq(&completion.before, previous),
                    "undo shares the committed mesh"
                );
            }
            assert_eq!(
                worker.shadow().read().expect("shadow").as_slice(),
                completion.mesh.vertices(),
                "the committed mesh is what was shown"
            );
            assert_picks_like_a_fresh_tree(&completion.mesh);
            previous = Some(completion.mesh);
        }
    }
}
