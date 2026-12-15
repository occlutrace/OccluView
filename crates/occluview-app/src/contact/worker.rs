//! Background thread that measures contact fields.
//!
//! One job runs at a time. A new submission replaces any queued job and
//! cancels the running one. Results carry the generation and request they
//! were produced for, and the viewer discards superseded answers. A spawn
//! failure, a panic, or a poisoned lock makes the worker unusable; the next
//! measurement request replaces it.

use std::collections::VecDeque;
use std::io;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
#[cfg(test)]
use std::time::Duration;

use occluview_align::{CancelFlag, Soup};
use occluview_contact::{compute_contact_field, ContactDiagnostics, ContactSettings, ContactStats};

/// Measurement identity: both layers' geometry id and pose hash plus the patch rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ContactJobKeys {
    /// `(geometry id, pose hash)` of the marked layer.
    pub(crate) subject: (u64, u64),
    /// `(geometry id, pose hash)` of the surface it is measured against.
    pub(crate) antagonist: (u64, u64),
    /// Whether the measurement flattens each penetration patch to its deepest value.
    pub(crate) flatten_patches: bool,
}

/// Why a job produced no field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ContactFailure {
    /// A layer carries no triangle.
    NoSurface,
    /// The worker could not produce a field.
    WorkerFailed,
}

/// One measurement request: identity, world-space geometry, and settings.
pub(crate) struct ContactJob {
    /// Generation that scopes results; another generation's result is stale.
    pub(crate) generation: u64,
    /// Assigned by `ContactWorker::submit`; the value the caller passes is ignored.
    pub(crate) request_id: u64,
    pub(crate) keys: ContactJobKeys,
    /// World-space subject vertex positions, xyz triples.
    pub(crate) subject_positions: Arc<Vec<f32>>,
    pub(crate) subject_indices: Arc<Vec<u32>>,
    /// World-space antagonist vertex positions, xyz triples.
    pub(crate) antagonist_positions: Arc<Vec<f32>>,
    pub(crate) antagonist_indices: Arc<Vec<u32>>,
    pub(crate) settings: ContactSettings,
}

/// Result of one job: both signed fields, statistics, and diagnostics, or a failure.
pub(crate) enum ContactOutcome {
    /// A field landed, one value per vertex on each side.
    Measured {
        /// Signed millimeters per subject vertex, in subject vertex order.
        subject_signed_mm: Vec<f32>,
        /// Signed millimeters per antagonist vertex, in antagonist vertex order.
        antagonist_signed_mm: Vec<f32>,
        stats: ContactStats,
        diagnostics: ContactDiagnostics,
    },
    Failed(ContactFailure),
}

/// A finished job: the generation and request it answers, and what it produced.
pub(crate) struct ContactCompletion {
    pub(crate) generation: u64,
    pub(crate) request_id: u64,
    pub(crate) keys: ContactJobKeys,
    pub(crate) outcome: ContactOutcome,
}

struct QueueState {
    jobs: VecDeque<ContactJob>,
    shutdown: bool,
}

/// Job slot and wake signal; the queue lock is always taken before the running-token lock.
struct JobQueue {
    state: Mutex<QueueState>,
    wake: Condvar,
}

/// Handle to the measurement thread, its queue, and the completions it published.
pub(crate) struct ContactWorker {
    queue: Arc<JobQueue>,
    completions: Arc<Mutex<Vec<ContactCompletion>>>,
    running: Arc<Mutex<Option<CancelFlag>>>,
    generation: Arc<AtomicU64>,
    request_sequence: Arc<AtomicU64>,
    busy: Arc<AtomicU64>,
    failed: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl ContactWorker {
    /// Spawn the measurement thread; a spawn failure marks the worker failed.
    pub(crate) fn spawn() -> Self {
        Self::spawn_with(|queue, completions, running, busy, failed| {
            thread::Builder::new()
                .name("occluview-contacts".into())
                .spawn(move || {
                    run_guarded(&failed, || {
                        run_worker(&queue, &completions, &running, &busy, &failed);
                    });
                    #[cfg(test)]
                    signal_waiters(&queue);
                })
        })
    }

    fn spawn_with<F>(spawn_thread: F) -> Self
    where
        F: FnOnce(
            Arc<JobQueue>,
            Arc<Mutex<Vec<ContactCompletion>>>,
            Arc<Mutex<Option<CancelFlag>>>,
            Arc<AtomicU64>,
            Arc<AtomicBool>,
        ) -> io::Result<JoinHandle<()>>,
    {
        let queue = Arc::new(JobQueue {
            state: Mutex::new(QueueState {
                jobs: VecDeque::new(),
                shutdown: false,
            }),
            wake: Condvar::new(),
        });
        let completions = Arc::new(Mutex::new(Vec::new()));
        let running: Arc<Mutex<Option<CancelFlag>>> = Arc::new(Mutex::new(None));
        let generation = Arc::new(AtomicU64::new(0));
        let request_sequence = Arc::new(AtomicU64::new(0));
        let busy = Arc::new(AtomicU64::new(0));
        let failed = Arc::new(AtomicBool::new(false));
        let handle = spawn_thread(
            Arc::clone(&queue),
            Arc::clone(&completions),
            Arc::clone(&running),
            Arc::clone(&busy),
            Arc::clone(&failed),
        )
        .map_err(|error| {
            tracing::warn!(%error, "contact worker thread could not be started");
            failed.store(true, Ordering::Release);
        })
        .ok();

        Self {
            queue,
            completions,
            running,
            generation,
            request_sequence,
            busy,
            failed,
            handle,
        }
    }

    #[cfg(test)]
    pub(crate) fn spawn_failing() -> Self {
        Self::spawn_with(|_, _, _, _, _| Err(io::Error::other("no thread for the test")))
    }

    #[cfg(test)]
    pub(crate) fn spawn_panicking() -> Self {
        Self::spawn_with(|queue, _, _, _, failed| {
            thread::Builder::new()
                .name("occluview-contacts-panic-test".into())
                .spawn(move || {
                    run_guarded(&failed, || panic!("a contact job body panicked"));
                    signal_waiters(&queue);
                })
        })
    }

    #[cfg(test)]
    pub(crate) fn wait_for_output(&self, timeout: Duration) -> bool {
        let Ok(state) = self.queue.state.lock() else {
            return false;
        };
        let Ok((_state, _)) = self.queue.wake.wait_timeout_while(state, timeout, |_| {
            self.completions
                .lock()
                .is_ok_and(|completions| completions.is_empty())
                && !self.has_failed()
        }) else {
            return false;
        };
        self.completions
            .lock()
            .is_ok_and(|completions| !completions.is_empty())
            || self.has_failed()
    }

    /// Whether the worker has failed: spawn failed, the thread panicked, or a lock was poisoned.
    pub(crate) fn has_failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

    #[cfg(test)]
    pub(crate) fn publish_for_tests(&self, completion: ContactCompletion) {
        if let Ok(mut published) = self.completions.lock() {
            published.push(completion);
        }
    }

    /// Move to a new generation; results still in flight are discarded.
    pub(crate) fn bump_generation(&self) -> u64 {
        let Ok(mut state) = self.queue.state.lock() else {
            mark_failed(&self.failed, "contact queue lock poisoned");
            let next = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
            self.clear_completions();
            return next;
        };
        let Ok(running) = self.running.lock() else {
            mark_failed(&self.failed, "contact running-job lock poisoned");
            state.jobs.clear();
            let next = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
            drop(state);
            self.clear_completions();
            return next;
        };
        cancel_running(&running);
        state.jobs.clear();
        let next = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        drop(running);
        drop(state);
        self.clear_completions();
        next
    }

    fn clear_completions(&self) {
        if let Ok(mut completions) = self.completions.lock() {
            completions.clear();
        } else {
            mark_failed(&self.failed, "contact completion lock poisoned");
        }
    }

    #[cfg(test)]
    #[must_use]
    fn latest_request(&self) -> Option<u64> {
        match self.request_sequence.load(Ordering::SeqCst) {
            0 => None,
            request => Some(request),
        }
    }

    /// Current generation; completions from another generation are stale.
    pub(crate) fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// Whether a job is queued or running; a failed worker is never busy.
    pub(crate) fn is_busy(&self) -> bool {
        if self.has_failed() {
            return false;
        }
        let queued = match self.queue.state.lock() {
            Ok(state) => !state.jobs.is_empty(),
            Err(_) => {
                mark_failed(&self.failed, "contact queue lock poisoned");
                return false;
            }
        };
        queued || self.busy.load(Ordering::SeqCst) > 0
    }

    /// Queue a job, replacing any queued job and canceling the current run.
    /// Returns the request id, or `None` when the worker has failed or cannot be used.
    #[must_use]
    pub(crate) fn submit(&self, job: ContactJob) -> Option<u64> {
        self.submit_with_queue_hook(job, || {})
    }

    fn submit_with_queue_hook<F>(&self, mut job: ContactJob, before_queue_lock: F) -> Option<u64>
    where
        F: FnOnce(),
    {
        if self.has_failed() {
            return None;
        }
        // Runs after the failed check and before the queue lock.
        before_queue_lock();
        let Ok(mut state) = self.queue.state.lock() else {
            mark_failed(&self.failed, "contact queue lock poisoned");
            return None;
        };
        let Ok(running) = self.running.lock() else {
            mark_failed(&self.failed, "contact running-job lock poisoned");
            return None;
        };
        // Queue lock first, as in the worker; it makes replace and cancel atomic.
        cancel_running(&running);
        let request_id = self.request_sequence.fetch_add(1, Ordering::SeqCst) + 1;
        job.request_id = request_id;
        state.jobs.clear();
        state.jobs.push_back(job);
        drop(running);
        drop(state);
        self.queue.wake.notify_one();
        Some(request_id)
    }

    /// Take completions for the current generation and newest request; older answers are dropped.
    #[must_use]
    pub(crate) fn drain(&self) -> Vec<ContactCompletion> {
        let current = self.generation();
        let newest = self.request_sequence.load(Ordering::SeqCst);
        let Ok(mut completions) = self.completions.lock() else {
            mark_failed(&self.failed, "contact completion lock poisoned");
            return Vec::new();
        };
        let drained: Vec<ContactCompletion> = completions.drain(..).collect();
        drained
            .into_iter()
            .filter(|completion| {
                completion.generation == current && completion.request_id == newest
            })
            .collect()
    }
}

impl Drop for ContactWorker {
    fn drop(&mut self) {
        if let Ok(mut state) = self.queue.state.lock() {
            if let Ok(running) = self.running.lock() {
                cancel_running(&running);
            } else {
                mark_failed(&self.failed, "contact running-job lock poisoned");
            }
            state.shutdown = true;
            state.jobs.clear();
        } else {
            mark_failed(&self.failed, "contact queue lock poisoned");
            if let Ok(running) = self.running.lock() {
                cancel_running(&running);
            }
        }
        self.queue.wake.notify_all();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

struct BusyGuard(Arc<AtomicU64>);

impl BusyGuard {
    fn new(counter: &Arc<AtomicU64>) -> Self {
        counter.fetch_add(1, Ordering::SeqCst);
        Self(Arc::clone(counter))
    }
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Run the worker body and mark the worker failed if it panics.
fn run_guarded<F>(failed: &Arc<AtomicBool>, body: F)
where
    F: FnOnce(),
{
    if catch_unwind(AssertUnwindSafe(body)).is_err() {
        mark_failed(failed, "contact worker panicked");
    }
}

/// The worker loop: take a job, run it, publish what came out.
fn run_worker(
    queue: &Arc<JobQueue>,
    completions: &Arc<Mutex<Vec<ContactCompletion>>>,
    running: &Arc<Mutex<Option<CancelFlag>>>,
    busy: &Arc<AtomicU64>,
    failed: &Arc<AtomicBool>,
) {
    run_worker_with_hooks(queue, completions, running, busy, failed, || {}, || {});
}

fn run_worker_with_hooks<AfterDequeue, AfterRunning>(
    queue: &Arc<JobQueue>,
    completions: &Arc<Mutex<Vec<ContactCompletion>>>,
    running: &Arc<Mutex<Option<CancelFlag>>>,
    busy: &Arc<AtomicU64>,
    failed: &Arc<AtomicBool>,
    mut after_dequeue: AfterDequeue,
    mut after_running: AfterRunning,
)
where
    AfterDequeue: FnMut(),
    AfterRunning: FnMut(),
{
    loop {
        let (job, cancel, _busy) = {
            let Ok(mut state) = queue.state.lock() else {
                mark_failed(failed, "contact queue lock poisoned");
                return;
            };
            while state.jobs.is_empty() && !state.shutdown {
                let Ok(next) = queue.wake.wait(state) else {
                    mark_failed(failed, "contact queue wait failed");
                    return;
                };
                state = next;
            }
            if state.shutdown {
                return;
            }
            let Some(job) = state.jobs.pop_front() else {
                continue;
            };
            // Deterministic test seam; the queue lock stays held until the running token
            // and busy hold are both visible.
            after_dequeue();
            let cancel = CancelFlag::new();
            let Ok(mut slot) = running.lock() else {
                mark_failed(failed, "contact running-job lock poisoned");
                return;
            };
            *slot = Some(cancel.clone());
            drop(slot);
            (job, cancel, BusyGuard::new(busy))
        };
        after_running();
        let outcome = execute(&job, &cancel);
        let abandoned = cancel.is_cancelled();
        let Ok(mut slot) = running.lock() else {
            mark_failed(failed, "contact running-job lock poisoned");
            return;
        };
        *slot = None;
        drop(slot);
        if abandoned {
            continue;
        }
        let Ok(mut published) = completions.lock() else {
            mark_failed(failed, "contact completion lock poisoned");
            return;
        };
        published.push(ContactCompletion {
            generation: job.generation,
            request_id: job.request_id,
            keys: job.keys,
            outcome,
        });
        drop(published);
        #[cfg(test)]
        signal_waiters(queue);
    }
}

/// Cancel the token if registered; callers hold the running-token lock.
fn cancel_running(running: &Option<CancelFlag>) {
    if let Some(flag) = running {
        flag.cancel();
    }
}

#[cfg(test)]
fn signal_waiters(queue: &JobQueue) {
    if let Ok(_state) = queue.state.lock() {
        queue.wake.notify_all();
    }
}

/// Wrap vertex slices as an unmasked surface for measurement.
fn world_soup<'a>(positions: &'a [f32], indices: &'a [u32]) -> Soup<'a> {
    Soup {
        positions,
        indices,
        mask: None,
    }
}

/// Run one job; unusable input or a mismatched field yields `Failed`.
fn execute(job: &ContactJob, cancel: &CancelFlag) -> ContactOutcome {
    if !carries_triangle(&job.subject_positions, &job.subject_indices)
        || !carries_triangle(&job.antagonist_positions, &job.antagonist_indices)
    {
        return ContactOutcome::Failed(ContactFailure::NoSurface);
    }

    let field = compute_contact_field(
        world_soup(&job.subject_positions, &job.subject_indices),
        world_soup(&job.antagonist_positions, &job.antagonist_indices),
        job.settings,
        cancel,
    );

    if field.subject_signed_mm.len() != job.subject_positions.len() / 3
        || field.antagonist_signed_mm.len() != job.antagonist_positions.len() / 3
    {
        return ContactOutcome::Failed(ContactFailure::WorkerFailed);
    }

    if field.diagnostics.index_failed {
        return ContactOutcome::Failed(ContactFailure::WorkerFailed);
    }

    tracing::info!(
        subject_verts = field.diagnostics.subject_verts,
        antagonist_verts = field.diagnostics.antagonist_verts,
        subject_measured = field.diagnostics.subject_measured,
        contact_area_mm2 = field.stats.contact_area_mm2,
        contacts = field.stats.contacts,
        worker_ms = field.diagnostics.worker_ms,
        "contact field measured"
    );

    ContactOutcome::Measured {
        subject_signed_mm: field.subject_signed_mm,
        antagonist_signed_mm: field.antagonist_signed_mm,
        stats: field.stats,
        diagnostics: field.diagnostics,
    }
}

/// Mark the worker failed and log the first reason.
fn mark_failed(failed: &AtomicBool, reason: &'static str) {
    if !failed.swap(true, Ordering::AcqRel) {
        tracing::warn!(reason, "contact worker cannot run");
    }
}

/// Whether the arrays have the shape of at least one triangle.
fn carries_triangle(positions: &[f32], indices: &[u32]) -> bool {
    positions.len() >= 9 && positions.len().is_multiple_of(3) && indices.len() >= 3
}

#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;
