//! Background thread that measures contact fields.
//! One job runs at a time; a new submission replaces the queued job and cancels the running one.

use std::collections::VecDeque;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

use occluview_align::{CancelFlag, Soup};
use occluview_contact::{ContactDiagnostics, ContactSettings, ContactStats, compute_contact_field};

#[cfg(any(test, feature = "test-support"))]
mod test_support;

/// Number of position floats per vertex.
const POSITION_COORDINATES: usize = 3;

/// Number of vertex indices in one triangle.
const TRIANGLE_VERTICES: usize = 3;

/// Minimum position floats needed for one triangle.
const MIN_TRIANGLE_POSITION_COORDINATES: usize = 9;

/// Input identity for one contact job: geometry, poses, and options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContactJobKeys {
    /// `(geometry id, pose hash)` of the marked layer.
    pub subject: (u64, u64),
    /// `(geometry id, pose hash)` of the surface it is measured against.
    pub antagonist: (u64, u64),
    /// Whether each contact patch is reduced to its deepest point.
    pub flatten_patches: bool,
}

/// Reason a contact measurement could not produce a usable field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactFailure {
    /// One of the layers has no triangle surface to measure.
    NoSurface,
    /// The computation failed, panicked, or returned unusable output.
    WorkerFailed,
}

/// One measurement request queued for the contact worker.
pub struct ContactJob {
    /// Generation that scopes results; another generation's result is stale.
    pub generation: u64,
    /// Assigned by `ContactWorker::submit`; the value the caller passes is ignored.
    pub request_id: u64,
    /// Input identity carried through to the completion.
    pub keys: ContactJobKeys,
    /// World-space subject vertex positions, xyz triples.
    pub subject_positions: Arc<Vec<f32>>,
    /// Triangle indices into the subject positions.
    pub subject_indices: Arc<Vec<u32>>,
    /// World-space antagonist vertex positions, xyz triples.
    pub antagonist_positions: Arc<Vec<f32>>,
    /// Triangle indices into the antagonist positions.
    pub antagonist_indices: Arc<Vec<u32>>,
    /// Search radius and flattening options for the measurement.
    pub settings: ContactSettings,
}

/// Outcome of running one contact job.
pub enum ContactOutcome {
    /// Both signed fields and their statistics were produced.
    Measured {
        /// Signed millimeters per subject vertex, in subject vertex order.
        subject_signed_mm: Vec<f32>,
        /// Signed millimeters per antagonist vertex, in antagonist vertex order.
        antagonist_signed_mm: Vec<f32>,
        /// Aggregate statistics computed from the subject field.
        stats: ContactStats,
        /// Vertex counts and timing recorded during measurement.
        diagnostics: ContactDiagnostics,
    },
    /// The job failed for the given reason.
    Failed(ContactFailure),
}

/// Finished job returned with the identifiers of its submission.
pub struct ContactCompletion {
    /// Generation the job belonged to; stale generations are discarded.
    pub generation: u64,
    /// Identifier assigned by `ContactWorker::submit`.
    pub request_id: u64,
    /// Input identity copied from the submitted job.
    pub keys: ContactJobKeys,
    /// Measured fields or the failure reason.
    pub outcome: ContactOutcome,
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

/// Handle to the background thread that measures contact fields.
pub struct ContactWorker {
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
    /// Start the worker thread; a spawn failure leaves it marked as failed.
    pub fn spawn() -> Self {
        Self::spawn_with(|queue, completions, running, busy, failed| {
            thread::Builder::new()
                .name("occluview-contacts".into())
                .spawn(move || {
                    run_guarded(&failed, || {
                        run_worker(&queue, &completions, &running, &busy, &failed);
                    });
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

    /// Whether the worker panicked, failed to start, or hit a poisoned lock.
    pub fn has_failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

    /// Move to a new generation; results still in flight are discarded.
    pub fn bump_generation(&self) -> u64 {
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
        cancel_running(running.as_ref());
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

    /// Current result generation used to reject stale completions.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// Whether a job is queued or running; a failed worker reports not busy.
    pub fn is_busy(&self) -> bool {
        if self.has_failed() {
            return false;
        }
        let queued = if let Ok(state) = self.queue.state.lock() {
            !state.jobs.is_empty()
        } else {
            mark_failed(&self.failed, "contact queue lock poisoned");
            return false;
        };
        queued || self.busy.load(Ordering::SeqCst) > 0
    }

    /// Queue a job, replacing any queued job and canceling the current run; returns the
    /// request id or `None` if unusable.
    #[must_use]
    pub fn submit(&self, mut job: ContactJob) -> Option<u64> {
        if self.has_failed() {
            return None;
        }
        let Ok(mut state) = self.queue.state.lock() else {
            mark_failed(&self.failed, "contact queue lock poisoned");
            return None;
        };
        let Ok(running) = self.running.lock() else {
            mark_failed(&self.failed, "contact running-job lock poisoned");
            return None;
        };
        if self.has_failed() {
            return None;
        }
        // Queue lock first, as in the worker; it makes replace and cancel atomic.
        cancel_running(running.as_ref());
        let request_id = self.request_sequence.fetch_add(1, Ordering::SeqCst) + 1;
        job.request_id = request_id;
        state.jobs.clear();
        state.jobs.push_back(job);
        drop(running);
        drop(state);
        self.queue.wake.notify_one();
        Some(request_id)
    }

    /// Remove and return completions for the current generation and newest request.
    #[must_use]
    pub fn drain(&self) -> Vec<ContactCompletion> {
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
                cancel_running(running.as_ref());
            } else {
                mark_failed(&self.failed, "contact running-job lock poisoned");
            }
            state.shutdown = true;
            state.jobs.clear();
        } else {
            mark_failed(&self.failed, "contact queue lock poisoned");
            if let Ok(running) = self.running.lock() {
                cancel_running(running.as_ref());
            }
        }
        self.queue.wake.notify_all();
        if let Some(handle) = self.handle.take() {
            // Joining only reaps the worker; panics are already reported through `failed`.
            drop(handle.join());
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

fn run_guarded<F>(failed: &Arc<AtomicBool>, body: F)
where
    F: FnOnce(),
{
    if catch_unwind(AssertUnwindSafe(body)).is_err() {
        mark_failed(failed, "contact worker panicked");
    }
}

fn run_worker(
    queue: &Arc<JobQueue>,
    completions: &Arc<Mutex<Vec<ContactCompletion>>>,
    running: &Arc<Mutex<Option<CancelFlag>>>,
    busy: &Arc<AtomicU64>,
    failed: &Arc<AtomicBool>,
) {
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
            let cancel = CancelFlag::new();
            let Ok(mut slot) = running.lock() else {
                mark_failed(failed, "contact running-job lock poisoned");
                return;
            };
            *slot = Some(cancel.clone());
            drop(slot);
            (job, cancel, BusyGuard::new(busy))
        };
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
    }
}

/// Cancel the token if registered; callers hold the running-token lock.
fn cancel_running(running: Option<&CancelFlag>) {
    if let Some(flag) = running {
        flag.cancel();
    }
}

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

    if field.subject_signed_mm.len() != job.subject_positions.len() / POSITION_COORDINATES
        || field.antagonist_signed_mm.len() != job.antagonist_positions.len() / POSITION_COORDINATES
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

fn mark_failed(failed: &AtomicBool, reason: &'static str) {
    if !failed.swap(true, Ordering::AcqRel) {
        tracing::warn!(reason, "contact worker cannot run");
    }
}

fn carries_triangle(positions: &[f32], indices: &[u32]) -> bool {
    positions.len() >= MIN_TRIANGLE_POSITION_COORDINATES
        && positions.len().is_multiple_of(POSITION_COORDINATES)
        && indices.len() >= TRIANGLE_VERTICES
        && indices.len().is_multiple_of(TRIANGLE_VERTICES)
}

#[cfg(test)]
mod tests;
