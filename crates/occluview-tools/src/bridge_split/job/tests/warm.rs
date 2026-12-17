//! Warm-up session scheduling and fencing tests for Bridge Split jobs.

use super::support::stale_warm_fixture;
use super::*;

fn warm_session(
    controller: &mut BridgeSplitController,
    entry: &SceneMesh,
    wake: &Arc<dyn Fn() + Send + Sync>,
    warm_started_rx: &mpsc::Receiver<usize>,
    timeout: Duration,
) -> (
    Option<BridgeSplitWarmGuard>,
    Result<usize, mpsc::RecvTimeoutError>,
) {
    controller.start(entry);
    let guard = controller.session().warm_guard();
    controller.warm_source(Arc::clone(wake));
    let started = warm_started_rx.recv_timeout(timeout);
    (guard, started)
}

fn submit_queued_warm_request(
    controller: &mut BridgeSplitController,
    guard: Option<BridgeSplitWarmGuard>,
    entry: &SceneMesh,
) -> bool {
    guard.is_some_and(|guard| {
        controller
            .worker_mut()
            .submit(test_input(guard.session_id, 1, entry))
            .is_ok()
    })
}

fn warm_start_pending(rx: &mpsc::Receiver<usize>) -> bool {
    matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty))
}

fn worker_stopped_failure(controller: &BridgeSplitController) -> bool {
    matches!(
        controller.session().failure(),
        Some(BridgeSplitToolError::WorkerStopped)
    )
}

fn assert_warm_session_guards(
    old_guard: Option<BridgeSplitWarmGuard>,
    current_guard: Option<BridgeSplitWarmGuard>,
    old_started: Result<usize, mpsc::RecvTimeoutError>,
    current_started: Result<usize, mpsc::RecvTimeoutError>,
    queued: bool,
) {
    assert_eq!(old_guard.map(|guard| guard.session_id), Some(1));
    assert_eq!(current_guard.map(|guard| guard.session_id), Some(2));
    assert_eq!(old_started, Ok(0));
    assert_eq!(current_started, Ok(1));
    assert!(queued);
}

fn assert_stale_warm_fenced(
    stale_woke: bool,
    stale_poll_changed: bool,
    stale_failure_visible: bool,
) {
    assert!(stale_woke);
    assert!(!stale_poll_changed);
    assert!(!stale_failure_visible);
}

fn assert_current_warm_failed(
    current_woke: bool,
    current_poll_changed: bool,
    current_failure_visible: bool,
) {
    assert!(current_woke);
    assert!(current_poll_changed);
    assert!(current_failure_visible);
}

#[test]
fn stale_warm_failure_is_fenced_and_current_failure_reaches_the_session() {
    let timeout = Duration::from_secs(5);
    let fixture = stale_warm_fixture();
    let worker = fixture.worker;
    let mut controller = BridgeSplitController::with_worker(worker);
    let entry = SceneMesh::new(Mesh::empty());
    let target = BridgeSplitTarget::capture(&entry);
    let (wake_tx, wake_rx) = mpsc::channel();
    let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        let _ignored = wake_tx.send(());
    });

    let (old_guard, old_started) = warm_session(
        &mut controller,
        &entry,
        &wake,
        &fixture.warm_started_rx,
        timeout,
    );

    controller.cancel();
    let (current_guard, current_started) = warm_session(
        &mut controller,
        &entry,
        &wake,
        &fixture.warm_started_rx,
        timeout,
    );
    let queued = submit_queued_warm_request(&mut controller, current_guard, &entry);

    let _ignored = fixture.first_warm_release_tx.send(());
    let stale_woke = wake_rx.recv_timeout(timeout).is_ok();
    let stale_poll_changed = controller.poll(Some(target));
    let stale_failure_visible = controller.session().failure().is_some();

    let _ignored = fixture.current_warm_release_tx.send(());
    let current_woke = wake_rx.recv_timeout(timeout).is_ok();
    let current_poll_changed = controller.poll(Some(target));
    controller.warm_source(Arc::clone(&wake));
    let no_retry_started = warm_start_pending(&fixture.warm_started_rx);
    let current_failure_visible = worker_stopped_failure(&controller);
    let current_mode = controller.session().mode();
    let no_pose = controller.session().pose().is_none();
    let pending_cleared = controller.worker_mut().queued_guard().is_none();
    let source_mesh_released = Arc::strong_count(&entry.mesh) == 2;
    let active_slots = lock_recover(&fixture.scheduler.state).active;
    let warm_count = fixture.warm_calls.load(Ordering::SeqCst);
    let compute_count = fixture.compute_calls.load(Ordering::SeqCst);
    drop(controller);

    assert_warm_session_guards(
        old_guard,
        current_guard,
        old_started,
        current_started,
        queued,
    );
    assert_stale_warm_fenced(stale_woke, stale_poll_changed, stale_failure_visible);
    assert_current_warm_failed(current_woke, current_poll_changed, current_failure_visible);
    assert_eq!(current_mode, BridgeSplitMode::Failed);
    assert!(no_pose);
    assert!(pending_cleared);
    assert!(source_mesh_released);
    assert!(no_retry_started);
    assert_eq!(active_slots, 0);
    assert_eq!(warm_count, 2);
    assert_eq!(compute_count, 0);
}

#[test]
fn a_rejected_submission_is_not_reported_as_in_flight() {
    let timeout = Duration::from_secs(5);
    let compute_calls = Arc::new(AtomicUsize::new(0));
    let worker = BridgeSplitWorker::with_parts(
        Arc::new({
            let compute_calls = Arc::clone(&compute_calls);
            move |_input| {
                compute_calls.fetch_add(1, Ordering::SeqCst);
                Err(BridgeSplitToolError::WorkerStopped)
            }
        }),
        Arc::new(|_mesh| Err(BridgeSplitToolError::WorkerStopped)),
        isolated_scheduler(),
    );
    let mut controller = BridgeSplitController::with_worker(worker);
    let entry = SceneMesh::new(Mesh::empty());
    controller.start(&entry);
    assert!(
        controller
            .session_mut()
            .plant(BridgeSplitPose {
                center: Vec3::new(1.0, 2.0, 3.0),
                normal: Vec3::Y,
                radius_mm: 8.0,
            })
            .is_some(),
        "a following session must plant the disc"
    );
    let (wake_tx, wake_rx) = mpsc::channel();
    let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        let _ignored = wake_tx.send(());
    });
    controller.warm_source(wake);
    assert_eq!(wake_rx.recv_timeout(timeout), Ok(()));

    assert!(
        !controller.submit_current_request(&entry),
        "a failed warm-up rejects the preview and must not report it as submitted"
    );
    assert_eq!(controller.session().mode(), BridgeSplitMode::Failed);
    assert!(matches!(
        controller.session().failure(),
        Some(BridgeSplitToolError::WorkerStopped)
    ));
    assert_eq!(compute_calls.load(Ordering::SeqCst), 0);
}
