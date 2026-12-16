//! Tests for Bridge Split job scheduling, cancellation and worker failures.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use glam::{Affine3A, Vec3};
use occluview_core::{Mesh, SceneMesh};
use occluview_mesh_edit::BridgeSplitRequest;

use crate::bridge_split::state::BridgeSplitGuard;
use crate::bridge_split::{
    BridgeSplitController, BridgeSplitMode, BridgeSplitPose, BridgeSplitTarget,
};

use super::{
    BridgeSplitJobInput, BridgeSplitScheduler, BridgeSplitToolError, BridgeSplitWarmGuard,
    BridgeSplitWorker, MAX_ACTIVE_BRIDGE_JOBS, lock_recover,
};

fn isolated_scheduler() -> Arc<BridgeSplitScheduler> {
    Arc::new(BridgeSplitScheduler::default())
}

struct ActiveCounter(Arc<AtomicUsize>);

impl Drop for ActiveCounter {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn test_input(session_id: u64, generation: u64, entry: &SceneMesh) -> BridgeSplitJobInput {
    BridgeSplitJobInput {
        mesh: Arc::clone(&entry.mesh),
        transform: Affine3A::IDENTITY,
        request: BridgeSplitRequest {
            center: Vec3::ZERO,
            normal: Vec3::X,
            kerf_mm: 0.05,
            disc_radius_mm: 5.0,
            max_disc_radius_mm: 10.0,
        },
        guard: BridgeSplitGuard {
            session_id,
            generation,
            target: BridgeSplitTarget::capture(entry),
        },
    }
}

fn controlled_worker(
    scheduler: Arc<BridgeSplitScheduler>,
    started: mpsc::Sender<(u64, u64, usize)>,
    release: mpsc::Receiver<()>,
    active: Arc<AtomicUsize>,
    maximum: Arc<AtomicUsize>,
) -> BridgeSplitWorker {
    let release = Arc::new(Mutex::new(release));
    let compute = move |input: BridgeSplitJobInput| {
        let now_active = active.fetch_add(1, Ordering::SeqCst) + 1;
        maximum.fetch_max(now_active, Ordering::SeqCst);
        let _counter = ActiveCounter(Arc::clone(&active));
        let _ = started.send((input.guard.session_id, input.guard.generation, now_active));
        if let Ok(receiver) = release.lock() {
            let _ = receiver.recv();
        }
        Err(BridgeSplitToolError::WorkerStopped)
    };
    BridgeSplitWorker::with_parts(Arc::new(compute), Arc::new(|_mesh| Ok(())), scheduler)
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one test exercises admission caps, queueing and completion ordering"
)]
fn process_admission_caps_jobs_and_keeps_only_latest_pending_per_worker() {
    let timeout = Duration::from_secs(5);
    let scheduler = isolated_scheduler();
    let active = Arc::new(AtomicUsize::new(0));
    let maximum = Arc::new(AtomicUsize::new(0));
    let (started_tx, started_rx) = mpsc::channel();
    let (release_first_tx, release_first_rx) = mpsc::channel();
    let (release_second_tx, release_second_rx) = mpsc::channel();
    let (release_waiting_tx, release_waiting_rx) = mpsc::channel();
    let (release_fair_tx, release_fair_rx) = mpsc::channel();
    let mut first = controlled_worker(
        Arc::clone(&scheduler),
        started_tx.clone(),
        release_first_rx,
        Arc::clone(&active),
        Arc::clone(&maximum),
    );
    let mut second = controlled_worker(
        Arc::clone(&scheduler),
        started_tx.clone(),
        release_second_rx,
        Arc::clone(&active),
        Arc::clone(&maximum),
    );
    let mut waiting = controlled_worker(
        Arc::clone(&scheduler),
        started_tx.clone(),
        release_waiting_rx,
        Arc::clone(&active),
        Arc::clone(&maximum),
    );
    let mut fair = controlled_worker(
        Arc::clone(&scheduler),
        started_tx.clone(),
        release_fair_rx,
        Arc::clone(&active),
        Arc::clone(&maximum),
    );
    let first_entry = SceneMesh::new(Mesh::empty());
    let second_entry = SceneMesh::new(Mesh::empty());
    let waiting_entry = SceneMesh::new(Mesh::empty());
    let fair_entry = SceneMesh::new(Mesh::empty());

    let _ = first.submit(test_input(1, 1, &first_entry));
    let first_started = started_rx.recv_timeout(timeout);
    let _ = second.submit(test_input(2, 1, &second_entry));
    let second_started = started_rx.recv_timeout(timeout);
    let _ = waiting.submit(test_input(3, 1, &waiting_entry));
    let _ = waiting.submit(test_input(3, 2, &waiting_entry));
    let _ = waiting.submit(test_input(3, 3, &waiting_entry));
    let _ = fair.submit(test_input(4, 1, &fair_entry));
    let early_start = started_rx.try_recv().ok();
    let (reserved_slots, queue_len, live_workers, queued_guard) = {
        let state = lock_recover(&scheduler.state);
        (
            state.active,
            state.ready.len(),
            state.workers.len(),
            waiting.queued_guard().map(|guard| guard.generation),
        )
    };

    let _ = release_first_tx.send(());
    let waiting_started = if early_start.is_none() {
        started_rx.recv_timeout(timeout).ok()
    } else {
        None
    };
    let _ = release_second_tx.send(());
    let fair_started = if waiting_started.is_some() {
        started_rx.recv_timeout(timeout).ok()
    } else {
        None
    };
    let _ = release_waiting_tx.send(());
    let _ = release_fair_tx.send(());
    drop((first, second, waiting, fair));

    assert_eq!(
        first_started.map(|(session, generation, _)| (session, generation)),
        Ok((1, 1))
    );
    assert_eq!(
        second_started.map(|(session, generation, _)| (session, generation)),
        Ok((2, 1))
    );
    assert_eq!(reserved_slots, 2);
    assert_eq!(queue_len, 2);
    assert!(queue_len <= live_workers);
    assert_eq!(queued_guard, Some(3));
    assert!(
        early_start.is_none(),
        "a third worker started before a slot opened"
    );
    assert_eq!(
        waiting_started.map(|(session, generation, _)| (session, generation)),
        Some((3, 3)),
        "the worker should run only its newest waiting generation"
    );
    assert_eq!(
        fair_started.map(|(session, generation, _)| (session, generation)),
        Some((4, 1)),
        "the next live worker should be admitted in queue order"
    );
    assert!(maximum.load(Ordering::SeqCst) <= MAX_ACTIVE_BRIDGE_JOBS);
}

#[test]
fn canceled_compute_keeps_its_slot_while_replacement_uses_the_second() {
    let timeout = Duration::from_secs(5);
    let scheduler = isolated_scheduler();
    let active = Arc::new(AtomicUsize::new(0));
    let maximum = Arc::new(AtomicUsize::new(0));
    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let mut worker = controlled_worker(
        scheduler.clone(),
        started_tx,
        release_rx,
        active,
        maximum.clone(),
    );
    let entry = SceneMesh::new(Mesh::empty());
    let (wake_tx, wake_rx) = mpsc::channel();

    let _ = worker.submit(test_input(10, 1, &entry));
    let first_started = started_rx.recv_timeout(timeout);
    worker.cancel();
    worker.set_wake(Arc::new(move || {
        let _ = wake_tx.send(());
    }));
    let _ = worker.submit(test_input(11, 1, &entry));
    let replacement_started = started_rx.recv_timeout(timeout);
    let active_slots = lock_recover(&scheduler.state).active;

    let _ = release_tx.send(());
    let _ = release_tx.send(());
    let replacement_woke = wake_rx.recv_timeout(timeout).is_ok();
    let output_guard = worker.poll().first().map(|output| output.guard);
    drop(worker);

    assert_eq!(
        first_started.map(|(session, generation, _)| (session, generation)),
        Ok((10, 1))
    );
    assert_eq!(replacement_started, Ok((11, 1, 2)));
    assert_eq!(active_slots, 2);
    assert!(replacement_woke);
    assert_eq!(
        output_guard.map(|guard| (guard.session_id, guard.generation)),
        Some((11, 1))
    );
}

#[test]
fn dropping_worker_releases_pending_input_but_keeps_active_slot_until_return() {
    let timeout = Duration::from_secs(5);
    let scheduler = isolated_scheduler();
    let active = Arc::new(AtomicUsize::new(0));
    let maximum = Arc::new(AtomicUsize::new(0));
    let (started_tx, started_rx) = mpsc::channel();
    let (release_first_tx, release_first_rx) = mpsc::channel();
    let (release_second_tx, release_second_rx) = mpsc::channel();
    let (release_waiting_tx, release_waiting_rx) = mpsc::channel();
    let (release_replacement_tx, release_replacement_rx) = mpsc::channel();
    let mut first = controlled_worker(
        Arc::clone(&scheduler),
        started_tx.clone(),
        release_first_rx,
        Arc::clone(&active),
        Arc::clone(&maximum),
    );
    let mut second = controlled_worker(
        Arc::clone(&scheduler),
        started_tx.clone(),
        release_second_rx,
        Arc::clone(&active),
        Arc::clone(&maximum),
    );
    let mut waiting = controlled_worker(
        Arc::clone(&scheduler),
        started_tx.clone(),
        release_waiting_rx,
        Arc::clone(&active),
        Arc::clone(&maximum),
    );
    let first_entry = SceneMesh::new(Mesh::empty());
    let second_entry = SceneMesh::new(Mesh::empty());
    let waiting_entry = SceneMesh::new(Mesh::empty());
    let replacement_entry = SceneMesh::new(Mesh::empty());

    let _ = first.submit(test_input(31, 1, &first_entry));
    let first_started = started_rx.recv_timeout(timeout);
    let _ = second.submit(test_input(32, 1, &second_entry));
    let second_started = started_rx.recv_timeout(timeout);
    let _ = waiting.submit(test_input(33, 1, &waiting_entry));
    let waiting_mesh_count_before_drop = Arc::strong_count(&waiting_entry.mesh);
    drop(waiting);
    let waiting_mesh_count_after_drop = Arc::strong_count(&waiting_entry.mesh);
    let registrations_after_waiting_drop = lock_recover(&scheduler.state).workers.len();

    let active_mesh_count_before_drop = Arc::strong_count(&first_entry.mesh);
    drop(first);
    let active_slots_after_drop = lock_recover(&scheduler.state).active;
    let active_mesh_count_after_drop = Arc::strong_count(&first_entry.mesh);
    let mut replacement = controlled_worker(
        Arc::clone(&scheduler),
        started_tx,
        release_replacement_rx,
        active,
        maximum.clone(),
    );
    let _ = replacement.submit(test_input(34, 1, &replacement_entry));
    let replacement_waited = matches!(started_rx.try_recv(), Err(mpsc::TryRecvError::Empty));

    let _ = release_second_tx.send(());
    let replacement_started = started_rx.recv_timeout(timeout);
    let _ = release_first_tx.send(());
    let _ = release_replacement_tx.send(());
    let _ = release_waiting_tx.send(());
    drop((second, replacement));

    assert_eq!(
        first_started.map(|(session, generation, _)| (session, generation)),
        Ok((31, 1))
    );
    assert_eq!(
        second_started.map(|(session, generation, _)| (session, generation)),
        Ok((32, 1))
    );
    assert_eq!(waiting_mesh_count_before_drop, 2);
    assert_eq!(waiting_mesh_count_after_drop, 1);
    assert_eq!(registrations_after_waiting_drop, 2);
    assert_eq!(active_slots_after_drop, 2);
    assert_eq!(active_mesh_count_before_drop, 2);
    assert_eq!(active_mesh_count_after_drop, 2);
    assert!(replacement_waited);
    assert_eq!(replacement_started, Ok((34, 1, 2)));
    assert!(maximum.load(Ordering::SeqCst) <= MAX_ACTIVE_BRIDGE_JOBS);
}

#[test]
fn entry_warming_uses_a_slot_before_its_preview_and_wakes_the_app() {
    let timeout = Duration::from_secs(5);
    let scheduler = isolated_scheduler();
    let entry = SceneMesh::new(Mesh::empty());
    let mesh = Arc::clone(&entry.mesh);
    let (warm_started_tx, warm_started_rx) = mpsc::channel();
    let (preview_started_tx, preview_started_rx) = mpsc::channel();
    let (warm_release_tx, warm_release_rx) = mpsc::channel();
    let (preview_release_tx, preview_release_rx) = mpsc::channel();
    let warm_release_rx = Arc::new(Mutex::new(warm_release_rx));
    let preview_release_rx = Arc::new(Mutex::new(preview_release_rx));
    let (wake_tx, wake_rx) = mpsc::channel();
    let mut worker = BridgeSplitWorker::with_parts(
        Arc::new({
            let preview_release_rx = Arc::clone(&preview_release_rx);
            move |input| {
                let _ = preview_started_tx.send(input.guard.generation);
                if let Ok(receiver) = preview_release_rx.lock() {
                    let _ = receiver.recv();
                }
                Err(BridgeSplitToolError::WorkerStopped)
            }
        }),
        Arc::new({
            let warm_release_rx = Arc::clone(&warm_release_rx);
            move |_mesh| {
                let _ = warm_started_tx.send(());
                if let Ok(receiver) = warm_release_rx.lock() {
                    let _ = receiver.recv();
                }
                Ok(())
            }
        }),
        scheduler.clone(),
    );

    worker.warm_source(
        Arc::clone(&mesh),
        BridgeSplitWarmGuard {
            session_id: 20,
            target: BridgeSplitTarget::capture(&entry),
        },
        Arc::new(move || {
            let _ = wake_tx.send(());
        }),
    );
    let warm_started = warm_started_rx.recv_timeout(timeout);
    let _ = worker.submit(test_input(20, 1, &entry));
    let queued_guard = worker.queued_guard().map(|guard| guard.generation);
    let preview_before_warm = preview_started_rx.try_recv().ok();

    let _ = warm_release_tx.send(());
    let warm_woke = wake_rx.recv_timeout(timeout).is_ok();
    let preview_started = preview_started_rx.recv_timeout(timeout);
    let _ = preview_release_tx.send(());
    drop(worker);

    assert_eq!(warm_started, Ok(()));
    assert_eq!(queued_guard, Some(1));
    assert!(preview_before_warm.is_none());
    assert!(warm_woke, "warming completion must request a poll/redraw");
    assert_eq!(preview_started, Ok(1));
}

#[test]
fn stale_warm_failure_is_fenced_and_current_failure_reaches_the_session() {
    let timeout = Duration::from_secs(5);
    let scheduler = isolated_scheduler();
    let warm_calls = Arc::new(AtomicUsize::new(0));
    let compute_calls = Arc::new(AtomicUsize::new(0));
    let (warm_started_tx, warm_started_rx) = mpsc::channel();
    let (first_warm_release_tx, first_warm_release_rx) = mpsc::channel();
    let (current_warm_release_tx, current_warm_release_rx) = mpsc::channel();
    let first_warm_release_rx = Arc::new(Mutex::new(first_warm_release_rx));
    let current_warm_release_rx = Arc::new(Mutex::new(current_warm_release_rx));
    let worker = BridgeSplitWorker::with_parts(
        Arc::new({
            let compute_calls = Arc::clone(&compute_calls);
            move |_input| {
                compute_calls.fetch_add(1, Ordering::SeqCst);
                Err(BridgeSplitToolError::WorkerStopped)
            }
        }),
        Arc::new({
            let warm_calls = Arc::clone(&warm_calls);
            let first_warm_release_rx = Arc::clone(&first_warm_release_rx);
            let current_warm_release_rx = Arc::clone(&current_warm_release_rx);
            move |_mesh| {
                let call = warm_calls.fetch_add(1, Ordering::SeqCst);
                let _ = warm_started_tx.send(call);
                let release = if call == 0 {
                    &first_warm_release_rx
                } else {
                    &current_warm_release_rx
                };
                if let Ok(receiver) = release.lock() {
                    let _ = receiver.recv();
                }
                Err(BridgeSplitToolError::WorkerStopped)
            }
        }),
        Arc::clone(&scheduler),
    );
    let mut controller = BridgeSplitController::with_worker(worker);
    let entry = SceneMesh::new(Mesh::empty());
    let target = BridgeSplitTarget::capture(&entry);
    let (wake_tx, wake_rx) = mpsc::channel();
    let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        let _ = wake_tx.send(());
    });

    controller.start(&entry);
    let old_guard = controller.session().warm_guard();
    controller.warm_source(Arc::clone(&wake));
    let old_started = warm_started_rx.recv_timeout(timeout);

    controller.cancel();
    controller.start(&entry);
    let current_guard = controller.session().warm_guard();
    controller.warm_source(Arc::clone(&wake));
    let current_started = warm_started_rx.recv_timeout(timeout);
    let queued = current_guard.is_some_and(|guard| {
        controller
            .worker_mut()
            .submit(test_input(guard.session_id, 1, &entry))
            .is_ok()
    });

    let _ = first_warm_release_tx.send(());
    let stale_woke = wake_rx.recv_timeout(timeout).is_ok();
    let stale_poll_changed = controller.poll(Some(target));
    let stale_failure_visible = controller.session().failure().is_some();

    let _ = current_warm_release_tx.send(());
    let current_woke = wake_rx.recv_timeout(timeout).is_ok();
    let current_poll_changed = controller.poll(Some(target));
    controller.warm_source(Arc::clone(&wake));
    let no_retry_started = matches!(warm_started_rx.try_recv(), Err(mpsc::TryRecvError::Empty));
    let current_failure_visible = matches!(
        controller.session().failure(),
        Some(BridgeSplitToolError::WorkerStopped)
    );
    let current_mode = controller.session().mode();
    let no_pose = controller.session().pose().is_none();
    let pending_cleared = controller.worker_mut().queued_guard().is_none();
    let source_mesh_released = Arc::strong_count(&entry.mesh) == 2;
    let active_slots = lock_recover(&scheduler.state).active;
    let warm_count = warm_calls.load(Ordering::SeqCst);
    let compute_count = compute_calls.load(Ordering::SeqCst);
    drop(controller);

    assert_eq!(old_guard.map(|guard| guard.session_id), Some(1));
    assert_eq!(current_guard.map(|guard| guard.session_id), Some(2));
    assert_eq!(old_started, Ok(0));
    assert_eq!(current_started, Ok(1));
    assert!(queued);
    assert!(stale_woke);
    assert!(!stale_poll_changed);
    assert!(!stale_failure_visible);
    assert!(current_woke);
    assert!(current_poll_changed);
    assert!(current_failure_visible);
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
        let _ = wake_tx.send(());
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

#[test]
fn dropping_workers_removes_registry_and_scheduler_queue_entries() {
    let scheduler = isolated_scheduler();
    for _ in 0..100 {
        let worker = BridgeSplitWorker::with_parts(
            Arc::new(|_input| Err(BridgeSplitToolError::WorkerStopped)),
            Arc::new(|_mesh| Ok(())),
            Arc::clone(&scheduler),
        );
        drop(worker);
    }

    let state = lock_recover(&scheduler.state);
    assert!(state.workers.is_empty());
    assert!(state.ready.is_empty());
    assert!(state.queued.is_empty());
}
