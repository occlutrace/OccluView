//! Contact worker dequeue-handoff cancellation test.

use super::super::test_support::{WorkerShared, run_worker_with_hooks};
use super::*;

struct HandoffFixture {
    worker: ContactWorker,
    dequeued_rx: mpsc::Receiver<()>,
    release_dequeue_tx: mpsc::Sender<()>,
    registered_rx: mpsc::Receiver<()>,
    release_execution_tx: mpsc::Sender<()>,
    at_queue_lock_tx: mpsc::Sender<()>,
    at_queue_lock_rx: mpsc::Receiver<()>,
    release_submit_tx: mpsc::Sender<()>,
    release_submit_rx: mpsc::Receiver<()>,
}

fn spawn_handoff_fixture() -> HandoffFixture {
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
                                let _ignored = dequeued_tx.send(());
                                let _ignored = release_dequeue_rx.recv();
                            }
                        },
                        move || {
                            if pause_after_registration.swap(false, Ordering::AcqRel) {
                                let _ignored = registered_tx.send(());
                                let _ignored = release_execution_rx.recv();
                            }
                        },
                        || {},
                    );
                });
                signal_waiters(&queue);
            })
    });
    HandoffFixture {
        worker,
        dequeued_rx,
        release_dequeue_tx,
        registered_rx,
        release_execution_tx,
        at_queue_lock_tx,
        at_queue_lock_rx,
        release_submit_tx,
        release_submit_rx,
    }
}

/// A submit paused before its queue lock cancels the token published after dequeue.
#[test]
fn a_submission_cancels_the_job_at_the_dequeue_handoff() {
    let HandoffFixture {
        worker,
        dequeued_rx,
        release_dequeue_tx,
        registered_rx,
        release_execution_tx,
        at_queue_lock_tx,
        at_queue_lock_rx,
        release_submit_tx,
        release_submit_rx,
    } = spawn_handoff_fixture();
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
                let _ignored = at_queue_lock_tx.send(());
                let _ignored = release_submit_rx.recv();
            });
            let cancelled = worker_ref
                .running
                .lock()
                .ok()
                .and_then(|running| running.as_ref().cloned())
                .is_some_and(|flag| flag.is_cancelled());
            let _ignored = submitted_tx.send((result, cancelled));
        });

        let at_queue_lock = at_queue_lock_rx.recv_timeout(Duration::from_secs(5));
        let _ignored = release_dequeue_tx.send(());
        let registered = registered_rx.recv_timeout(Duration::from_secs(5));
        let _ignored = release_submit_tx.send(());
        let second_request = submitted_rx.recv_timeout(Duration::from_secs(5));
        // Open every worker gate before asserting so teardown cannot hang.
        let _ignored = release_execution_tx.send(());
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
