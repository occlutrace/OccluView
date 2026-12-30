//! Align worker lifecycle, generation and lock failure tests.

use super::*;

#[test]
fn a_job_of_the_current_generation_comes_back() {
    let (worker, repaint_rx) = worker_with_repaint();
    let generation = worker.generation();
    worker.submit(observable_measure_job(generation));
    let completions = harvest_one(&worker, &repaint_rx);
    assert_eq!(
        completions.len(),
        1,
        "one submitted measurement, one result expected"
    );
    assert!(matches!(
        completions[0].outcome,
        AlignOutcome::Measured { .. }
    ));
}

#[test]
fn a_point_fit_corrects_the_submitted_placement() {
    use glam::{Affine3A, DQuat, DVec3, Quat, Vec3};

    let placed = Affine3A::from_scale_rotation_translation(
        Vec3::splat(1.25),
        Quat::from_rotation_z(0.4),
        Vec3::new(3.0, -2.0, 1.0),
    );
    // The correction undoes the placement's turn and shift, leaving the scale.
    let back = DQuat::from_rotation_z(-f64::from(0.4_f32));
    let correction = Rigid::new(back, -(back * DVec3::new(3.0, -2.0, 1.0)));
    let world = placed.as_daffine3();
    let pairs = [
        DVec3::new(1.0, 1.0, 0.2),
        DVec3::new(9.0, 2.0, -0.1),
        DVec3::new(5.0, 9.0, 0.3),
        DVec3::new(2.0, 7.0, 0.0),
    ]
    .map(|moving| WorldPair {
        moving,
        moving_normal: DVec3::Z,
        fixed: correction.apply(world.transform_point3(moving)),
        fixed_normal: DVec3::Z,
    });

    let (worker, repaint_rx) = worker_with_repaint();
    let generation = worker.generation();
    worker.submit(AlignJob {
        kind: AlignJobKind::Align,
        authored_pose: placed,
        pairs: pairs.to_vec(),
        ..observable_measure_job(generation)
    });
    let completions = harvest_one(&worker, &repaint_rx);
    let [
        AlignCompletion {
            outcome:
                AlignOutcome::Aligned {
                    correction: found,
                    rejected,
                },
            ..
        },
    ] = completions.as_slice()
    else {
        panic!("a point fit answers with one fitted correction");
    };
    assert!(rejected.is_empty(), "{rejected:?}");
    assert!(found.rotation.angle_between(correction.rotation) < 1e-6);
    assert!(
        (found.translation - correction.translation).length() < 1e-5,
        "{:?} against {:?}",
        found.translation,
        correction.translation
    );
}

#[test]
fn a_published_result_requests_a_ui_frame() {
    let (worker, receiver) = worker_with_repaint();
    let generation = worker.generation();
    assert!(worker.submit(observable_measure_job(generation)));

    assert!(
        receiver.recv_timeout(Duration::from_secs(5)).is_ok(),
        "the completion path must wake the UI after publishing"
    );
    assert!(worker.has_pending_output());
}

#[test]
fn a_worker_lock_failure_is_observable() {
    let (mut worker, receiver) = worker_with_repaint();
    worker.poison_queue_for_tests();

    assert!(
        receiver.recv_timeout(Duration::from_secs(1)).is_ok(),
        "a terminal worker failure must wake the UI after `busy` clears"
    );
    assert!(
        worker.has_failed(),
        "a dead Align worker must be visible to the UI"
    );
}

#[test]
fn a_poisoned_queue_lock_marks_the_worker_failed_on_busy_check() {
    let worker = AlignWorker::spawn();
    let queue = Arc::clone(&worker.queue);
    drop(
        thread::spawn(move || {
            let _guard = queue.state.lock().expect("queue lock before poisoning");
            panic!("poison the align worker queue");
        })
        .join(),
    );

    assert!(!worker.is_busy());
    assert!(
        worker.has_failed(),
        "a queue lock failure must latch visibly even when checked through is_busy"
    );
}

#[test]
fn a_poisoned_completion_lock_ends_the_poll() {
    let worker = AlignWorker::spawn();
    let completions = Arc::clone(&worker.completions);
    drop(
        thread::spawn(move || {
            let _guard = completions
                .lock()
                .expect("completion lock before poisoning");
            panic!("poison the align worker completions");
        })
        .join(),
    );

    assert!(!worker.has_pending_output());
    assert!(worker.has_failed());
}

#[test]
fn a_result_from_an_abandoned_generation_is_dropped() {
    let (worker, _repaint_rx) = worker_with_repaint();
    let generation = worker.generation();
    worker.submit(measure_job(generation));
    let next = worker.bump_generation();
    assert!(next > generation, "the generation has to move");
    wait_until_worker_idle(&worker);
    assert!(
        worker.drain().is_empty(),
        "a measurement of a pose the operator has left must not be applied"
    );
}

#[test]
fn abandoning_clears_work_that_had_not_started() {
    let (worker, repaint_rx) = worker_with_repaint();
    let generation = worker.generation();
    for _ in 0..4 {
        worker.submit(measure_job(generation));
    }
    worker.bump_generation();
    wait_until_worker_idle(&worker);
    assert!(worker.drain().is_empty());

    let fresh = worker.generation();
    worker.submit(measure_job(fresh));
    assert_eq!(
        harvest_one(&worker, &repaint_rx).len(),
        1,
        "the worker still takes work"
    );
}

#[test]
fn a_second_job_of_the_same_kind_replaces_the_one_still_queued() {
    let (worker, repaint_rx) = worker_with_repaint();
    let generation = worker.generation();
    for _ in 0..5 {
        worker.submit(measure_job(generation));
    }
    let completions = harvest_one(&worker, &repaint_rx);
    assert!(
        completions.len() == 1,
        "five submissions produced {} results: only the newest request may answer",
        completions.len()
    );
}

#[test]
fn an_older_same_generation_completion_is_not_applied() {
    let (worker, repaint_rx) = worker_with_repaint();
    let generation = worker.generation();
    worker.submit(measure_job(generation));
    worker.submit(measure_job(generation));

    let completions = harvest_one(&worker, &repaint_rx);
    assert_eq!(
        completions.len(),
        1,
        "only the newest same-generation request may reach the UI"
    );
    assert_eq!(completions[0].request_id, 2);
}

/// An idle worker with the given busy counter and no thread to reap.
fn worker_without_thread(busy: u64) -> AlignWorker {
    AlignWorker {
        queue: Arc::new(JobQueue {
            state: Mutex::new(QueueState {
                jobs: VecDeque::new(),
                shutdown: false,
            }),
            wake: Condvar::new(),
        }),
        completions: Arc::new(Mutex::new(Vec::new())),
        running: Arc::new(Mutex::new(None)),
        generation: Arc::new(AtomicU64::new(0)),
        request_sequence: Arc::new(AtomicU64::new(0)),
        busy: Arc::new(AtomicU64::new(busy)),
        failed: Arc::new(AtomicBool::new(false)),
        handle: None,
    }
}

#[test]
fn is_busy_is_false_once_a_queue_poison_fails_the_worker() {
    let worker = worker_without_thread(1);
    let queue = Arc::clone(&worker.queue);
    drop(
        thread::spawn(move || {
            let _guard = queue.state.lock().expect("queue lock before poisoning");
            panic!("poison the align worker queue");
        })
        .join(),
    );

    let busy = worker.is_busy();
    assert!(
        worker.has_failed(),
        "the poisoned queue lock must latch the worker as failed"
    );
    assert!(
        !busy,
        "a failed worker reports not busy even while its busy counter is nonzero"
    );
}

/// Two clicked pairs on the 10 mm sheets: moving x maps to fixed y. The moving normals are
/// +Z and the fixed ones `fixed_normal`.
fn two_pair_correction(orientation: Orientation, fixed_normal: DVec3) -> Rigid {
    let (worker, repaint_rx) = worker_with_repaint();
    let generation = worker.generation();
    let mut job = observable_measure_job(generation);
    job.kind = AlignJobKind::Align;
    job.settings.orientation = orientation;
    job.pairs = vec![
        WorldPair {
            moving: DVec3::new(2.0, 5.0, 0.0),
            moving_normal: DVec3::Z,
            fixed: DVec3::new(5.0, 2.0, 0.0),
            fixed_normal,
        },
        WorldPair {
            moving: DVec3::new(8.0, 5.0, 0.0),
            moving_normal: DVec3::Z,
            fixed: DVec3::new(5.0, 8.0, 0.0),
            fixed_normal,
        },
    ];
    worker.submit(job);
    match harvest_one(&worker, &repaint_rx).remove(0).outcome {
        AlignOutcome::Aligned { correction, .. } => correction,
        _ => panic!("two pairs answer with one correction"),
    }
}

#[test]
fn two_pairs_face_the_scans_the_way_the_orientation_setting_says() {
    // Facing kept: a quarter turn about +Z, (x, y, z) -> (10 - y, x, z).
    // Facing reversed: the same with a half turn about the pair line, -> (y, x, -z).
    let probe = DVec3::new(3.0, 1.0, 1.0);
    let kept = DVec3::new(9.0, 3.0, 1.0);
    let reversed = DVec3::new(1.0, 3.0, -1.0);
    for (orientation, fixed_normal, expected) in [
        (Orientation::Match, DVec3::Z, kept),
        (Orientation::Match, DVec3::NEG_Z, reversed),
        (Orientation::Inverted, DVec3::NEG_Z, kept),
        (Orientation::Inverted, DVec3::Z, reversed),
    ] {
        let found = two_pair_correction(orientation, fixed_normal).apply(probe);
        assert!(
            (found - expected).length() < 1e-9,
            "{orientation:?} against {fixed_normal}: {found}, not {expected}"
        );
    }
}
