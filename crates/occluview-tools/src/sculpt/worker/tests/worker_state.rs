//! Sculpt worker clock, publication, pick and rejection tests.

use super::*;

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

#[test]
#[should_panic(expected = "a terminal worker must have stopped")]
fn terminal_output_guard_rejects_a_worker_that_is_only_idle() {
    let mut worker = test_worker();
    assert_no_further_output(&mut worker);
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
fn a_queue_poisoned_while_waiting_reports_failure() {
    let mesh = quad_mesh(Some("poisoned-wait")).expect("test mesh");
    let mut worker = SculptWorker::spawn_for_tests(session_for(&mesh));
    worker.set_queue_paused_for_tests(true);
    assert!(
        worker.wait_until_paused_for_tests(Duration::from_secs(2)),
        "the test worker must block in the paused queue wait"
    );
    let queue = Arc::clone(&worker.queue);
    let poison = thread::spawn(move || {
        let _guard = queue.state.lock().expect("queue state lock");
        panic!("test poison");
    });
    assert!(
        poison.join().is_err(),
        "the helper thread must poison the queue"
    );
    worker.queue.wake.notify_all();
    let handle = worker.worker_thread.take().expect("worker thread");
    drop(handle.join());
    assert_eq!(
        worker.take_error(),
        Some(SculptFailure::WorkerStatePoisoned),
        "a queue poisoned while the test worker waits must latch WorkerStatePoisoned"
    );
}

#[test]
fn clearing_pause_after_a_poison_wakes_the_worker() {
    let mesh = quad_mesh(Some("resume-poison")).expect("test mesh");
    let mut worker = SculptWorker::spawn_for_tests(session_for(&mesh));
    worker.set_queue_paused_for_tests(true);
    assert!(
        worker.wait_until_paused_for_tests(Duration::from_secs(2)),
        "the test worker must block in the paused queue wait"
    );
    let queue = Arc::clone(&worker.queue);
    let poison = thread::spawn(move || {
        let _guard = queue.state.lock().expect("queue state lock");
        panic!("test poison");
    });
    assert!(
        poison.join().is_err(),
        "the helper thread must poison the queue"
    );
    worker.set_queue_paused_for_tests(false);
    wait_for_worker_stop(&mut worker);
}

#[test]
fn a_failure_taken_by_the_frame_thread_still_counts_for_the_worker() {
    let mesh = quad_mesh(Some("worker-test")).expect("test mesh");
    let worker = SculptWorker::spawn(session_for(&mesh));

    worker.state.set_error(SculptFailure::WorkerStatePoisoned);
    assert_eq!(
        worker.take_error(),
        Some(SculptFailure::WorkerStatePoisoned)
    );

    assert!(worker.state.has_error());
}
