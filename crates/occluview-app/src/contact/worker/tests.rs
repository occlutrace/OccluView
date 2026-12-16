//! Tests for the contact worker's queue, generations, and refusals.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use occluview_align::CancelFlag;
use occluview_contact::{ContactSettings, SEARCH_RADIUS_MM};

use super::*;

/// A flat square, two triangles, all vertices on `z`, in world coordinates.
fn plate(z: f32, size: f32) -> (Arc<Vec<f32>>, Arc<Vec<u32>>) {
    let positions = Arc::new(vec![0.0, 0.0, z, size, 0.0, z, size, size, z, 0.0, size, z]);
    let indices = Arc::new(vec![0, 1, 2, 0, 2, 3]);
    (positions, indices)
}

fn job_keys(offset: u64, flatten: bool) -> ContactJobKeys {
    ContactJobKeys {
        subject: (1, 2),
        antagonist: (3, offset),
        flatten_patches: flatten,
    }
}

fn make_job(worker: &ContactWorker, offset: u64, z_gap: f32) -> ContactJob {
    let (subject_positions, subject_indices) = plate(0.0, 1.0);
    let (antagonist_positions, antagonist_indices) = plate(z_gap, 1.0);
    ContactJob {
        generation: worker.generation(),
        request_id: 0,
        keys: job_keys(offset, false),
        subject_positions,
        subject_indices,
        antagonist_positions,
        antagonist_indices,
        settings: ContactSettings {
            search_radius_mm: SEARCH_RADIUS_MM,
            flatten_patches: false,
        },
    }
}

fn completion_for(worker: &ContactWorker, offset: u64, z_gap: f32) -> ContactCompletion {
    let job = make_job(worker, offset, z_gap);
    let outcome = execute(&job, &CancelFlag::new());
    ContactCompletion {
        generation: job.generation,
        request_id: job.request_id,
        keys: job.keys,
        outcome,
    }
}

/// Wait up to `deadline` for one completion to drain.
fn wait_for_completion(worker: &ContactWorker, deadline: Duration) -> Option<ContactCompletion> {
    let deadline = Instant::now() + deadline;
    loop {
        let drained = worker.drain();
        if let Some(completion) = drained.into_iter().next() {
            return Some(completion);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() || !worker.wait_for_output(remaining) || worker.has_failed() {
            return None;
        }
    }
}

fn spawn_gated_worker(
    thread_name: &'static str,
) -> (ContactWorker, mpsc::Receiver<()>, mpsc::Sender<()>) {
    let (started_tx, started_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let worker = ContactWorker::spawn_with(move |queue, completions, running, busy, failed| {
        thread::Builder::new()
            .name(thread_name.into())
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
                            let _ = started_tx.send(());
                            let _ = release_rx.recv();
                        },
                    );
                });
                signal_waiters(&queue);
            })
    });
    (worker, started_rx, release_tx)
}

/// The worker's core contract: a value per vertex on both sides, plus counters.
#[test]
fn a_measurement_comes_back_for_both_sides() {
    let worker = ContactWorker::spawn();
    let _ = worker.submit(make_job(&worker, 0, 0.05));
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
    let _ = worker.submit(ContactJob {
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
    let _ = worker.submit(ContactJob {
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
    let _ = worker.submit(make_job(&worker, 0, -0.1));
    let first = worker.latest_request().expect("the first submission");
    let _ = worker.submit(make_job(&worker, 7, -0.1));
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
fn a_worker_without_a_thread_refuses_to_accept_work() {
    let worker = ContactWorker::spawn_failing();
    assert!(worker.has_failed());
    assert!(
        worker.submit(make_job(&worker, 0, -0.1)).is_none(),
        "a job with no executor must not be queued"
    );
    assert!(!worker.is_busy());
}

#[test]
fn a_worker_failing_before_the_queue_lock_refuses_the_submission() {
    let worker = ContactWorker::spawn();
    let failed = Arc::clone(&worker.failed);
    let submitted = worker.submit_with_queue_hook(make_job(&worker, 0, -0.1), || {
        failed.store(true, Ordering::Release);
    });
    assert!(worker.has_failed());
    assert!(
        submitted.is_none(),
        "a worker that failed before the queue lock must not accept work"
    );
}

#[test]
fn a_busy_hold_is_released_when_the_job_body_panics() {
    let counter = Arc::new(AtomicU64::new(0));
    let panicked = catch_unwind({
        let counter = Arc::clone(&counter);
        move || {
            let _busy = BusyGuard::new(&counter);
            assert_eq!(counter.load(Ordering::SeqCst), 1);
            panic!("the job body panicked");
        }
    });

    assert!(panicked.is_err());
    assert_eq!(
        counter.load(Ordering::SeqCst),
        0,
        "the counter must come back down even when the job unwinds"
    );
}

#[test]
fn a_panicking_worker_latches_a_failure_and_stops_looking_busy() {
    let worker = ContactWorker::spawn_panicking();
    assert!(
        worker.submit(make_job(&worker, 0, -0.1)).is_some(),
        "the job reaches the panicking worker"
    );

    assert!(
        worker.wait_for_output(Duration::from_secs(10)),
        "the panicking worker reports its terminal failure"
    );

    assert!(
        worker.has_failed(),
        "a panicked worker must latch a failure"
    );
    assert!(
        !worker.is_busy(),
        "a dead worker must not hold the busy counter"
    );
    assert!(
        worker.submit(make_job(&worker, 0, -0.1)).is_none(),
        "no new work may be queued for a dead worker"
    );
}

#[test]
fn a_poisoned_completion_lock_marks_the_worker_failed() {
    let worker = ContactWorker::spawn();
    let completions = Arc::clone(&worker.completions);
    let _ = thread::spawn(move || {
        let _held = completions.lock().expect("completion lock");
        panic!("poison the completion queue");
    })
    .join();
    assert!(
        worker.completions.lock().is_err(),
        "the completion lock must be poisoned"
    );
    let _ = worker.submit(make_job(&worker, 0, -0.1));
    let deadline = Instant::now() + Duration::from_secs(2);
    while !worker.has_failed() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(
        worker.has_failed(),
        "a poisoned completion lock must mark the worker failed"
    );
    assert!(
        worker.submit(make_job(&worker, 0, -0.1)).is_none(),
        "no new work may be queued for a dead worker"
    );
}

#[test]
fn a_poisoned_queue_lock_marks_the_worker_failed() {
    let worker = ContactWorker::spawn_with(|_, _, _, _, _| {
        thread::Builder::new()
            .name("occluview-contacts-poison-test".into())
            .spawn(|| {})
    });
    let queue = Arc::clone(&worker.queue);
    let _ = thread::spawn(move || {
        let _held = queue.state.lock().expect("queue lock");
        panic!("poison the queue lock");
    })
    .join();
    assert!(
        !worker.is_busy(),
        "a worker with a poisoned queue lock is not busy"
    );
    assert!(
        worker.has_failed(),
        "a poisoned queue lock must mark the worker failed"
    );
}

#[test]
fn a_generation_bump_discards_in_flight_work() {
    let (started_tx, started_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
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
                            let _ = started_tx.send(());
                            let _ = release_rx.recv();
                        },
                    );
                });
                signal_waiters(&queue);
            })
    });
    let _ = worker.submit(make_job(&worker, 0, -0.1));
    assert_eq!(
        started_rx.recv_timeout(Duration::from_secs(5)),
        Ok(()),
        "the job must reach its execution gate"
    );
    worker.bump_generation();
    assert!(release_tx.send(()).is_ok());
    let deadline = Instant::now() + Duration::from_secs(5);
    while worker.is_busy() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
    assert!(!worker.is_busy(), "the cancelled job must finish");
    assert!(
        worker
            .completions
            .lock()
            .expect("completion queue")
            .is_empty(),
        "a bumped job must not publish a completion"
    );
    let _ = worker.submit(make_job(&worker, 2, -0.1));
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
    let _ = worker.submit(make_job(&worker, 0, -0.1));
    let _ = worker.submit(make_job(&worker, 5, -0.1));
    let completion = wait_for_completion(&worker, Duration::from_secs(20)).expect("a completion");
    assert_eq!(completion.keys, job_keys(5, false));
}

#[test]
fn dropping_the_worker_stops_it_cleanly() {
    let worker = ContactWorker::spawn();
    let _ = worker.submit(make_job(&worker, 0, -0.1));
    drop(worker);
}

/// A submit paused before its queue lock cancels the token published after dequeue.
#[test]
fn a_submission_cancels_the_job_at_the_dequeue_handoff() {
    let (dequeued_tx, dequeued_rx) = mpsc::channel();
    let (release_dequeue_tx, release_dequeue_rx) = mpsc::channel();
    let (registered_tx, registered_rx) = mpsc::channel();
    let (release_execution_tx, release_execution_rx) = mpsc::channel();
    let (at_queue_lock_tx, at_queue_lock_rx) = mpsc::channel();
    let (release_submit_tx, release_submit_rx) = mpsc::channel();
    let pause_after_dequeue = Arc::new(AtomicBool::new(true));
    let pause_after_registration = Arc::new(AtomicBool::new(true));
    let worker = ContactWorker::spawn_with(move |queue, completions, running, busy, failed| {
        let pause_after_dequeue = Arc::clone(&pause_after_dequeue);
        let pause_after_registration = Arc::clone(&pause_after_registration);
        thread::Builder::new()
            .name("occluview-contacts-handoff-test".into())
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
                        move || {
                            if pause_after_dequeue.swap(false, Ordering::AcqRel) {
                                let _ = dequeued_tx.send(());
                                let _ = release_dequeue_rx.recv();
                            }
                        },
                        move || {
                            if pause_after_registration.swap(false, Ordering::AcqRel) {
                                let _ = registered_tx.send(());
                                let _ = release_execution_rx.recv();
                            }
                        },
                    );
                });
                signal_waiters(&queue);
            })
    });

    let first_request = worker.submit(make_job(&worker, 0, -0.1));
    let dequeue_seen = dequeued_rx.recv_timeout(Duration::from_secs(5));
    let queue_held_at_handoff = matches!(
        worker.queue.state.try_lock(),
        Err(std::sync::TryLockError::WouldBlock)
    );
    let next_job = make_job(&worker, 7, -0.1);
    let (submitted_tx, submitted_rx) = mpsc::channel();

    let (at_queue_lock, registered, submitted) = thread::scope(|scope| {
        let worker_ref = &worker;
        scope.spawn(move || {
            let result = worker_ref.submit_with_queue_hook(next_job, || {
                let _ = at_queue_lock_tx.send(());
                let _ = release_submit_rx.recv();
            });
            let cancelled = worker_ref
                .running
                .lock()
                .ok()
                .and_then(|running| running.as_ref().cloned())
                .is_some_and(|flag| flag.is_cancelled());
            let _ = submitted_tx.send((result, cancelled));
        });

        let at_queue_lock = at_queue_lock_rx.recv_timeout(Duration::from_secs(5));
        let _ = release_dequeue_tx.send(());
        let registered = registered_rx.recv_timeout(Duration::from_secs(5));
        let _ = release_submit_tx.send(());
        let second_request = submitted_rx.recv_timeout(Duration::from_secs(5));
        // Open every worker gate before asserting so teardown cannot hang.
        let _ = release_execution_tx.send(());
        (at_queue_lock, registered, second_request)
    });

    assert!(
        dequeue_seen.is_ok(),
        "the worker must reach the handoff gate"
    );
    assert!(
        queue_held_at_handoff,
        "dequeue and token publication must exclude concurrent queue mutation"
    );
    assert!(
        at_queue_lock.is_ok(),
        "the submit must reach its queue-lock boundary"
    );
    assert!(registered.is_ok(), "the active token must be published");
    assert!(submitted.is_ok(), "the concurrent submit must complete");
    let (second_request, cancelled) = submitted.expect("the submit result");
    assert_ne!(
        first_request.expect("first queued job"),
        second_request.expect("queued"),
        "a superseding submission must receive a fresh request identity"
    );
    assert!(
        cancelled,
        "the submitter must cancel the registered active job"
    );
}

#[test]
fn the_worker_reports_itself_busy() {
    let (worker, started_rx, release_tx) = spawn_gated_worker("occluview-contacts-busy-test");

    let _ = worker.submit(make_job(&worker, 0, -0.1));
    assert_eq!(
        started_rx.recv_timeout(Duration::from_secs(5)),
        Ok(()),
        "the job must reach its execution gate"
    );
    assert!(
        worker.is_busy(),
        "a registered running job makes the worker busy"
    );
    assert!(release_tx.send(()).is_ok());
    let _ = wait_for_completion(&worker, Duration::from_secs(20));
}

#[test]
fn a_busy_worker_with_a_poisoned_queue_lock_is_not_busy() {
    let (worker, started_rx, release_tx) =
        spawn_gated_worker("occluview-contacts-busy-poison-test");

    let _ = worker.submit(make_job(&worker, 0, -0.05));
    assert_eq!(
        started_rx.recv_timeout(Duration::from_secs(5)),
        Ok(()),
        "the job must reach its execution gate"
    );
    let queue = Arc::clone(&worker.queue);
    let _ = thread::spawn(move || {
        let _held = queue.state.lock().expect("queue lock");
        panic!("poison the queue lock");
    })
    .join();
    assert!(
        !worker.is_busy(),
        "a worker whose queue lock is poisoned is not busy even while a job holds the busy counter"
    );
    assert!(
        worker.has_failed(),
        "a poisoned queue lock marks the worker failed"
    );
    assert!(release_tx.send(()).is_ok());
}

#[test]
fn publishing_releases_the_completion_lock_before_the_queue_wake() {
    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let worker = ContactWorker::spawn_with(move |queue, completions, running, busy, failed| {
        thread::Builder::new()
            .name("occluview-contacts-publish-lock-test".into())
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
                            let _ = started_tx.send(());
                            let _ = release_rx.recv();
                        },
                    );
                });
                signal_waiters(&queue);
            })
    });

    let _ = worker.submit(make_job(&worker, 0, -0.1));
    assert_eq!(started_rx.recv_timeout(Duration::from_secs(5)), Ok(()));
    let queue_guard = worker.queue.state.lock().expect("queue lock");
    let _ = release_tx.send(());
    let mut blocked = false;
    let mut published = false;
    let deadline = Instant::now() + Duration::from_secs(5);
    let lock_deadline = Instant::now() + Duration::from_secs(1);
    loop {
        if let Ok(completions) = worker.completions.try_lock() {
            if !completions.is_empty() {
                published = true;
                break;
            }
        } else if Instant::now() >= lock_deadline {
            blocked = true;
            break;
        }
        if Instant::now() >= deadline {
            break;
        }
        thread::sleep(Duration::from_millis(1));
    }
    drop(queue_guard);
    assert!(
        !blocked,
        "completion publication must drop the completion lock before taking the queue lock"
    );
    assert!(
        published,
        "the worker must publish its completion before waiting on the queue wake"
    );
}
