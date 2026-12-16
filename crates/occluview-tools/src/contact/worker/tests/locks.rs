//! Contact worker lock failures, panic latching and busy state tests.

use super::*;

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
    drop(
        thread::spawn(move || {
            let _held = completions.lock().expect("completion lock");
            panic!("poison the completion queue");
        })
        .join(),
    );
    assert!(
        worker.completions.lock().is_err(),
        "the completion lock must be poisoned"
    );
    let _ignored = worker.submit(make_job(&worker, 0, -0.1));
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
    drop(
        thread::spawn(move || {
            let _held = queue.state.lock().expect("queue lock");
            panic!("poison the queue lock");
        })
        .join(),
    );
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
fn the_worker_reports_itself_busy() {
    let (worker, started_rx, release_tx) = spawn_gated_worker("occluview-contacts-busy-test");

    let _ignored = worker.submit(make_job(&worker, 0, -0.1));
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
    drop(wait_for_completion(&worker, Duration::from_secs(20)));
}

#[test]
fn a_busy_worker_with_a_poisoned_queue_lock_is_not_busy() {
    let (worker, started_rx, release_tx) =
        spawn_gated_worker("occluview-contacts-busy-poison-test");

    let _ignored = worker.submit(make_job(&worker, 0, -0.05));
    assert_eq!(
        started_rx.recv_timeout(Duration::from_secs(5)),
        Ok(()),
        "the job must reach its execution gate"
    );
    let queue = Arc::clone(&worker.queue);
    drop(
        thread::spawn(move || {
            let _held = queue.state.lock().expect("queue lock");
            panic!("poison the queue lock");
        })
        .join(),
    );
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
                            let _ignored = started_tx.send(());
                            let _ignored = release_rx.recv();
                        },
                    );
                });
                signal_waiters(&queue);
            })
    });

    let _ignored = worker.submit(make_job(&worker, 0, -0.1));
    assert_eq!(started_rx.recv_timeout(Duration::from_secs(5)), Ok(()));
    let queue_guard = worker.queue.state.lock().expect("queue lock");
    let _ignored = release_tx.send(());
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
