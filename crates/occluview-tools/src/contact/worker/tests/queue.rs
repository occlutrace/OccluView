//! Contact worker queue, measurement outcomes and generation tests.

use super::super::test_support::{WorkerShared, run_worker_with_hooks};
use super::*;

/// The worker's core contract: a value per vertex on both sides, plus counters.
#[test]
fn a_measurement_comes_back_for_both_sides() {
    let worker = ContactWorker::spawn();
    let _ignored = worker.submit(make_job(&worker, 0, 0.05));
    let completion = wait_for_completion(&worker, Duration::from_secs(20)).expect("a completion");
    assert_eq!(completion.keys, job_keys(0, false));
    match completion.outcome {
        ContactOutcome::Measured {
            subject_signed_mm,
            antagonist_signed_mm,
            stats,
            diagnostics,
        } => {
            assert_eq!(subject_signed_mm.len(), 4);
            assert_eq!(antagonist_signed_mm.len(), 4);
            assert_eq!(diagnostics.subject_verts, 4);
            assert_eq!(diagnostics.antagonist_verts, 4);
            // Each side measures along the other's outward normal: -0.05 is
            // penetration, +0.05 is a gap.
            for value in &subject_signed_mm {
                assert!(value.is_finite(), "no vertex may be out of reach here");
                assert!(
                    (value + 0.05).abs() < 0.005,
                    "a twentieth of a millimetre of interference reads as -0.05: {value}"
                );
            }
            for value in &antagonist_signed_mm {
                assert!(value.is_finite(), "no vertex may be out of reach here");
                assert!(
                    (value - 0.05).abs() < 0.005,
                    "the opposing side reads the same overlap as a clearance: {value}"
                );
            }
            assert!(
                (stats.contact_area_mm2 - 1.0).abs() < 0.01,
                "a fully loaded 1 mm square reads 1 mm2 of contact: {}",
                stats.contact_area_mm2
            );
            assert_eq!(stats.contacts, 1, "one patch of contact, not two");
        }
        ContactOutcome::Failed(reason) => panic!("a plate pair must measure, got {reason:?}"),
    }
}

#[test]
fn a_layer_with_no_surface_is_refused() {
    let worker = ContactWorker::spawn();
    let (subject_positions, subject_indices) = plate(0.0, 1.0);
    let (antagonist_positions, _) = plate(-0.1, 1.0);
    let _ignored = worker.submit(ContactJob {
        generation: worker.generation(),
        request_id: 0,
        keys: job_keys(1, false),
        subject_positions,
        subject_indices,
        antagonist_positions,
        antagonist_indices: Arc::new(Vec::new()),
        settings: ContactSettings::default(),
    });
    let completion = wait_for_completion(&worker, Duration::from_secs(20)).expect("a completion");
    assert!(matches!(
        completion.outcome,
        ContactOutcome::Failed(ContactFailure::NoSurface)
    ));
}

#[test]
fn a_pair_whose_index_cannot_be_built_is_a_failed_measurement() {
    let worker = ContactWorker::spawn();
    let (subject_positions, subject_indices) = plate(0.0, 1.0);
    // A single degenerate triangle passes the worker's triangle check but
    // leaves the surface index with no usable facet.
    let antagonist_positions = Arc::new(vec![0.0, 0.0, 0.1, 0.0, 0.0, 0.1, 0.0, 0.0, 0.1]);
    let _ignored = worker.submit(ContactJob {
        generation: worker.generation(),
        request_id: 0,
        keys: job_keys(2, false),
        subject_positions,
        subject_indices,
        antagonist_positions,
        antagonist_indices: Arc::new(vec![0, 1, 2]),
        settings: ContactSettings::default(),
    });
    let completion = wait_for_completion(&worker, Duration::from_secs(20)).expect("a completion");
    assert!(matches!(
        completion.outcome,
        ContactOutcome::Failed(ContactFailure::WorkerFailed)
    ));
}

#[test]
fn a_superseded_request_cannot_answer_the_latest_one() {
    let worker = ContactWorker::spawn();
    assert_eq!(worker.latest_request(), None, "nothing submitted yet");
    let _ignored = worker.submit(make_job(&worker, 0, -0.1));
    let first = worker.latest_request().expect("the first submission");
    let _ignored = worker.submit(make_job(&worker, 7, -0.1));
    let second = worker.latest_request().expect("the second submission");
    assert_ne!(
        first, second,
        "submitting again retires the previous request"
    );
}

#[test]
fn a_completion_for_a_superseded_request_is_not_drained() {
    let worker = ContactWorker::spawn();
    let first_id = worker.submit(make_job(&worker, 1, -0.1)).expect("queued");
    let mut stale = completion_for(&worker, 1, 0.05);
    stale.request_id = first_id;
    worker.publish_for_tests(stale);
    let second_id = worker.submit(make_job(&worker, 2, -0.1)).expect("queued");
    assert_ne!(first_id, second_id);
    let drained = worker.drain();
    assert!(
        drained
            .iter()
            .all(|completion| completion.keys != job_keys(1, false)),
        "the superseded completion must not be delivered as the current answer"
    );
    let second = match drained
        .into_iter()
        .find(|completion| completion.request_id == second_id)
    {
        Some(completion) => completion,
        None => wait_for_completion(&worker, Duration::from_secs(20)).expect("a completion"),
    };
    assert_eq!(second.keys, job_keys(2, false));
    assert_eq!(second.request_id, second_id);
}

#[test]
fn a_completion_from_a_previous_generation_is_not_drained() {
    let worker = ContactWorker::spawn();
    worker.bump_generation();
    let mut stale = completion_for(&worker, 1, 0.05);
    stale.generation = worker.generation() - 1;
    worker.publish_for_tests(stale);
    assert!(
        worker.drain().is_empty(),
        "a completion from an older generation must not be delivered"
    );
}

#[test]
fn a_generation_bump_discards_in_flight_work() {
    let (started_tx, started_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let (job_done_tx, job_done_rx) = mpsc::channel::<()>();
    let worker = ContactWorker::spawn_with(move |queue, completions, running, busy, failed| {
        thread::Builder::new()
            .name("occluview-contacts-bump-test".into())
            .spawn(move || {
                run_guarded(&failed, || {
                    run_worker_with_hooks(
                        WorkerShared {
                            queue: &queue,
                            completions: &completions,
                            running: &running,
                            busy: &busy,
                            failed: &failed,
                        },
                        || {},
                        move || {
                            let _ignored = started_tx.send(());
                            let _ignored = release_rx.recv();
                        },
                        move || {
                            let _ignored = job_done_tx.send(());
                        },
                    );
                });
                signal_waiters(&queue);
            })
    });
    let _ignored = worker.submit(make_job(&worker, 0, -0.1));
    assert_eq!(
        started_rx.recv_timeout(Duration::from_secs(5)),
        Ok(()),
        "the job must reach its execution gate"
    );
    worker.bump_generation();
    assert!(release_tx.send(()).is_ok());
    assert_eq!(
        job_done_rx.recv_timeout(Duration::from_secs(5)),
        Ok(()),
        "the cancelled job must finish"
    );
    assert!(!worker.is_busy(), "the cancelled job must finish");
    assert!(
        worker
            .completions
            .lock()
            .expect("completion queue")
            .is_empty(),
        "a bumped job must not publish a completion"
    );
    let _ignored = worker.submit(make_job(&worker, 2, -0.1));
    assert_eq!(
        started_rx.recv_timeout(Duration::from_secs(5)),
        Ok(()),
        "the following job must reach its execution gate"
    );
    assert!(release_tx.send(()).is_ok());
    let completion = wait_for_completion(&worker, Duration::from_secs(20)).expect("a completion");
    assert_eq!(completion.keys, job_keys(2, false));
}

#[test]
fn a_new_submission_replaces_the_queued_one() {
    let worker = ContactWorker::spawn();
    let _ignored = worker.submit(make_job(&worker, 0, -0.1));
    let _ignored = worker.submit(make_job(&worker, 5, -0.1));
    let completion = wait_for_completion(&worker, Duration::from_secs(20)).expect("a completion");
    assert_eq!(completion.keys, job_keys(5, false));
}

#[test]
fn dropping_the_worker_stops_it_cleanly() {
    let worker = ContactWorker::spawn();
    let _ignored = worker.submit(make_job(&worker, 0, -0.1));
    drop(worker);
}
