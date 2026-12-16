//! Tests for Bridge Split worker failures and controller integration.

use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use occluview_mesh_edit::BridgeSplitError;

use super::super::job::BridgeSplitWorker;
use super::super::test_fixtures::{
    poll_controller_until, poll_worker_until, sample_entry, sample_input, sample_pose,
    sample_result,
};
use super::super::{
    BridgeSplitController, BridgeSplitMode, BridgeSplitTarget, BridgeSplitToolError,
};

#[test]
fn worker_failure_becomes_typed_tool_failure() {
    let entry = sample_entry();
    let live_target = BridgeSplitTarget::capture(&entry);
    let mut controller =
        BridgeSplitController::with_worker(BridgeSplitWorker::spawn_with_compute(|_input| {
            Err(BridgeSplitToolError::Kernel(
                BridgeSplitError::NoIntersection,
            ))
        }));
    controller.start(&entry);
    let Some(planted) = controller.session_mut().plant(sample_pose(8.0)) else {
        panic!("a following session must plant the disc");
    };
    assert_eq!(planted.generation, 1);
    assert!(controller.submit_current_request(&entry));

    assert!(poll_controller_until(&mut controller, Some(live_target)));
    assert_eq!(controller.session().mode(), BridgeSplitMode::Failed);
    assert!(matches!(
        controller.session().failure(),
        Some(BridgeSplitToolError::Kernel(
            BridgeSplitError::NoIntersection
        ))
    ));
}

#[test]
fn worker_coalesces_newest_request_with_one_active_and_one_queued_slot() {
    let (started_tx, started_rx) = mpsc::channel::<(u64, u64)>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let release_rx = Arc::new(Mutex::new(release_rx));
    let mut worker = BridgeSplitWorker::spawn_with_compute({
        let release_rx = Arc::clone(&release_rx);
        move |input| {
            let _ignored = started_tx.send((input.guard.session_id, input.guard.generation));
            if let Ok(receiver) = release_rx.lock() {
                let _ignored = receiver.recv();
            }
            Ok(sample_result(input.request.max_disc_radius_mm))
        }
    });

    assert!(worker.submit(sample_input(7, 1, 8.0)).is_ok());
    assert!(worker.submit(sample_input(7, 2, 9.0)).is_ok());
    assert!(worker.submit(sample_input(7, 3, 10.0)).is_ok());
    assert_eq!(
        worker
            .active_guard()
            .map(|guard| (guard.session_id, guard.generation)),
        Some((7, 1))
    );
    assert_eq!(
        worker
            .queued_guard()
            .map(|guard| (guard.session_id, guard.generation)),
        Some((7, 3))
    );
    assert_eq!(started_rx.recv_timeout(Duration::from_secs(1)), Ok((7, 1)));

    assert!(release_tx.send(()).is_ok());
    assert_eq!(started_rx.recv_timeout(Duration::from_secs(1)), Ok((7, 3)));
    assert!(
        worker.poll().is_empty(),
        "a superseded active result must not be delivered"
    );

    assert!(release_tx.send(()).is_ok());
    let second_result = poll_worker_until(&mut worker);
    assert_eq!(second_result.len(), 1);
    assert_eq!(
        (
            second_result[0].guard.session_id,
            second_result[0].guard.generation
        ),
        (7, 3)
    );
    assert!(worker.active_guard().is_none());
    assert!(worker.queued_guard().is_none());
}

#[test]
fn dropping_worker_does_not_wait_for_active_compute() {
    let timeout = Duration::from_secs(5);
    let (compute_started_tx, compute_started_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let release_rx = Arc::new(Mutex::new(release_rx));
    let (worker_exited_tx, worker_exited_rx) = mpsc::channel::<()>();
    let exit_signal = ThreadExitSignal(worker_exited_tx);
    let mut worker = BridgeSplitWorker::spawn_with_compute({
        let release_rx = Arc::clone(&release_rx);
        move |input| {
            // Owned by the closure, so it drops when the worker thread ends.
            let _keep_exit_signal_alive = &exit_signal;
            let _ignored = compute_started_tx.send(());
            if let Ok(receiver) = release_rx.lock() {
                let _ignored = receiver.recv();
            }
            Ok(sample_result(input.request.max_disc_radius_mm))
        }
    });

    assert!(worker.submit(sample_input(9, 1, 8.0)).is_ok());
    assert_eq!(compute_started_rx.recv_timeout(timeout), Ok(()));

    let (drop_started_tx, drop_started_rx) = mpsc::channel::<()>();
    let (drop_done_tx, drop_done_rx) = mpsc::channel::<()>();
    let dropper = thread::spawn(move || {
        let _ignored = drop_started_tx.send(());
        drop(worker);
        let _ignored = drop_done_tx.send(());
    });
    assert_eq!(drop_started_rx.recv_timeout(timeout), Ok(()));

    let drop_before_release = drop_done_rx.recv_timeout(timeout);
    assert!(release_tx.send(()).is_ok());
    assert_eq!(worker_exited_rx.recv_timeout(timeout), Ok(()));
    assert!(dropper.join().is_ok());
    assert_eq!(drop_before_release, Ok(()));
}

/// Sends on drop so a test can observe that the worker thread has exited.
struct ThreadExitSignal(mpsc::Sender<()>);

impl Drop for ThreadExitSignal {
    fn drop(&mut self) {
        let _ignored = self.0.send(());
    }
}
