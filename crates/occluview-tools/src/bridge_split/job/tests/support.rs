//! Shared fixtures for Bridge Split job scheduling tests.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use super::super::{BridgeSplitScheduler, BridgeSplitToolError, BridgeSplitWorker};
use super::{controlled_worker, isolated_scheduler};

pub(super) struct AdmissionRig {
    pub(super) scheduler: Arc<BridgeSplitScheduler>,
    pub(super) maximum: Arc<AtomicUsize>,
    pub(super) started_rx: mpsc::Receiver<(u64, u64, usize)>,
    pub(super) first: BridgeSplitWorker,
    pub(super) second: BridgeSplitWorker,
    pub(super) waiting: BridgeSplitWorker,
    pub(super) fair: BridgeSplitWorker,
    pub(super) release_first_tx: mpsc::Sender<()>,
    pub(super) release_second_tx: mpsc::Sender<()>,
    pub(super) release_waiting_tx: mpsc::Sender<()>,
    pub(super) release_fair_tx: mpsc::Sender<()>,
}

pub(super) fn admission_rig() -> AdmissionRig {
    let scheduler = isolated_scheduler();
    let active = Arc::new(AtomicUsize::new(0));
    let maximum = Arc::new(AtomicUsize::new(0));
    let (started_tx, started_rx) = mpsc::channel();
    let (release_first_tx, release_first_rx) = mpsc::channel();
    let (release_second_tx, release_second_rx) = mpsc::channel();
    let (release_waiting_tx, release_waiting_rx) = mpsc::channel();
    let (release_fair_tx, release_fair_rx) = mpsc::channel();
    let first = controlled_worker(
        Arc::clone(&scheduler),
        started_tx.clone(),
        release_first_rx,
        Arc::clone(&active),
        Arc::clone(&maximum),
    );
    let second = controlled_worker(
        Arc::clone(&scheduler),
        started_tx.clone(),
        release_second_rx,
        Arc::clone(&active),
        Arc::clone(&maximum),
    );
    let waiting = controlled_worker(
        Arc::clone(&scheduler),
        started_tx.clone(),
        release_waiting_rx,
        Arc::clone(&active),
        Arc::clone(&maximum),
    );
    let fair = controlled_worker(
        Arc::clone(&scheduler),
        started_tx.clone(),
        release_fair_rx,
        Arc::clone(&active),
        Arc::clone(&maximum),
    );
    AdmissionRig {
        scheduler,
        maximum,
        started_rx,
        first,
        second,
        waiting,
        fair,
        release_first_tx,
        release_second_tx,
        release_waiting_tx,
        release_fair_tx,
    }
}

pub(super) struct StaleWarmFixture {
    pub(super) scheduler: Arc<BridgeSplitScheduler>,
    pub(super) warm_calls: Arc<AtomicUsize>,
    pub(super) compute_calls: Arc<AtomicUsize>,
    pub(super) warm_started_rx: mpsc::Receiver<usize>,
    pub(super) first_warm_release_tx: mpsc::Sender<()>,
    pub(super) current_warm_release_tx: mpsc::Sender<()>,
    pub(super) worker: BridgeSplitWorker,
}

pub(super) fn stale_warm_fixture() -> StaleWarmFixture {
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
                let _ignored = warm_started_tx.send(call);
                let release = if call == 0 {
                    &first_warm_release_rx
                } else {
                    &current_warm_release_rx
                };
                if let Ok(receiver) = release.lock() {
                    let _ignored = receiver.recv();
                }
                Err(BridgeSplitToolError::WorkerStopped)
            }
        }),
        Arc::clone(&scheduler),
    );
    StaleWarmFixture {
        scheduler,
        warm_calls,
        compute_calls,
        warm_started_rx,
        first_warm_release_tx,
        current_warm_release_tx,
        worker,
    }
}
