//! Background execution for Align Scans: one worker thread; a submission replaces the
//! queued job and cancels the running one.

mod job;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

use eframe::egui;
use glam::{Affine3A, DVec3};

use occluview_align::{
    AlignmentInputError, AlignmentSearchResult, CancelFlag, DeviationStats, FitRejection,
    Observability, Orientation, Rigid,
};
#[cfg(test)]
use occluview_geometry::surface::BuildOutcome;

use self::job::{WorkerCache, run_job};
use super::settings::AlignSettings;
use crate::ui::palette::RGBA_CHANNELS;

#[cfg(test)]
use self::job::{surface_index, surface_outcome};

/// One correspondence: moving point and normal in the layer's local frame, fixed in world.
#[derive(Clone, Copy, Debug)]
pub struct WorldPair {
    pub moving: DVec3,
    pub moving_normal: DVec3,
    pub fixed: DVec3,
    pub fixed_normal: DVec3,
}

/// Inputs a measurement depends on; the job's settings must agree with
/// `influence_radius_bits` and `orientation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeasureKey {
    pub moving: (u64, u64),
    pub fixed: SurfaceKey,
    pub mask: u64,
    /// The influence radius, in raw bits so the key compares exactly.
    pub influence_radius_bits: u64,
    pub orientation: Orientation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurfaceKey {
    pub geometry: u64,
    pub pose: u64,
    pub markings: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignJobKind {
    Align,
    Refine,
    Measure,
}

/// One unit of work; moving geometry is local, fixed geometry is world, and `pose` is
/// the placement a deviation measures from.
pub struct AlignJob {
    pub generation: u64,
    /// Assigned by [`AlignWorker::submit`]; a caller's value is ignored.
    pub request_id: u64,
    pub kind: AlignJobKind,
    pub moving_positions: Arc<Vec<f32>>,
    pub moving_indices: Arc<Vec<u32>>,
    pub fixed_world_positions: Arc<Vec<f32>>,
    pub fixed_indices: Arc<Vec<u32>>,
    pub measure_key: MeasureKey,
    pub pose: Rigid,
    /// Authored affine, kept out of the rigid fit so its scale survives.
    pub authored_pose: Affine3A,
    pub pairs: Vec<WorldPair>,
    pub mask: Option<Arc<Vec<u8>>>,
    /// Masked fixed triangles are left out of the surface index entirely.
    pub fixed_mask: Option<Arc<Vec<u8>>>,
    pub settings: AlignSettings,
}

/// Why a job produced nothing trustworthy; the panel renders the copy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AlignFailure {
    Fit(FitRejection),
    FixedSurfaceMissing,
    MovingSurfaceMissing,
    /// No map to show: partial build, canceled job, or no cached map.
    MeasurementUnavailable,
    /// The map does not expose enough rigid motion to confirm the match.
    MeasurementUnobservable,
}

pub enum AlignOutcome {
    /// The clicked pairs were fitted; the pose corrects the submitted placement.
    Aligned {
        correction: Rigid,
        rejected: Vec<u32>,
    },
    /// A surface search finished, best pose first, each correcting the submitted placement.
    Candidates(AlignmentSearchResult),
    InvalidInput(AlignmentInputError),
    Measured {
        /// sRGB RGBA per moving vertex, in submitted position order.
        colors: Vec<[u8; RGBA_CHANNELS]>,
        stats: DeviationStats,
        seen: Option<Observability>,
        /// Display scale the colors were painted at, in mm.
        scale_mm: f64,
    },
    Failed {
        rejection: AlignFailure,
    },
}

pub struct AlignCompletion {
    pub generation: u64,
    pub request_id: u64,
    pub outcome: AlignOutcome,
}

struct QueueState {
    jobs: VecDeque<AlignJob>,
    shutdown: bool,
}

struct JobQueue {
    /// Queued jobs and shutdown flag. Lock order: this mutex, then the worker's running-job slot.
    state: Mutex<QueueState>,
    wake: Condvar,
}

struct WorkerThread {
    queue: Arc<JobQueue>,
    completions: Arc<Mutex<Vec<AlignCompletion>>>,
    running: Arc<Mutex<Option<CancelFlag>>>,
    busy: Arc<AtomicU64>,
    failed: Arc<AtomicBool>,
    repaint_ctx: Option<egui::Context>,
}

pub struct AlignWorker {
    queue: Arc<JobQueue>,
    completions: Arc<Mutex<Vec<AlignCompletion>>>,
    running: Arc<Mutex<Option<CancelFlag>>>,
    generation: Arc<AtomicU64>,
    request_sequence: Arc<AtomicU64>,
    busy: Arc<AtomicU64>,
    failed: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl AlignWorker {
    #[cfg(any(test, feature = "test-support"))]
    pub fn spawn() -> Self {
        Self::spawn_inner(None)
    }

    pub fn spawn_with_repaint(repaint_ctx: egui::Context) -> Self {
        Self::spawn_inner(Some(repaint_ctx))
    }

    fn spawn_inner(repaint_ctx: Option<egui::Context>) -> Self {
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

        let thread_state = WorkerThread {
            queue: Arc::clone(&queue),
            completions: Arc::clone(&completions),
            running: Arc::clone(&running),
            busy: Arc::clone(&busy),
            failed: Arc::clone(&failed),
            repaint_ctx: repaint_ctx.clone(),
        };
        let handle = thread::Builder::new()
            .name("occluview-align".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run_worker(&thread_state);
                }));
                if let Err(payload) = result {
                    mark_failed(
                        &thread_state.failed,
                        "align worker panicked",
                        Some(panic_message(payload)),
                    );
                }
                if thread_state.failed.load(Ordering::Acquire)
                    && let Some(ctx) = thread_state.repaint_ctx.as_ref()
                {
                    ctx.request_repaint();
                }
            })
            .map_err(|error| {
                mark_failed(&failed, "thread spawn failed", Some(error.to_string()));
            })
            .ok();
        if handle.is_none()
            && let Some(ctx) = repaint_ctx.as_ref()
        {
            ctx.request_repaint();
        }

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

    #[cfg(any(test, feature = "test-support"))]
    pub fn publish_for_tests(&self, generation: u64, outcome: AlignOutcome) {
        let request_id = self.request_sequence.load(Ordering::SeqCst);
        if let Ok(mut published) = self.completions.lock() {
            published.push(AlignCompletion {
                generation,
                request_id,
                outcome,
            });
        }
    }

    /// Test-only helper: poison the align worker's queue lock.
    ///
    /// # Panics
    ///
    /// A helper thread deliberately panics to poison the queue lock; this method
    /// joins it and does not propagate the panic.
    #[cfg(any(test, feature = "test-support"))]
    #[allow(
        clippy::expect_used,
        clippy::panic,
        clippy::unwrap_used,
        reason = "Test-support helper compiled for workspace tests."
    )]
    pub fn poison_queue_for_tests(&mut self) {
        let queue = Arc::clone(&self.queue);
        drop(
            thread::spawn(move || {
                let _guard = queue.state.lock().expect("queue lock before poisoning");
                panic!("poison the align worker queue");
            })
            .join(),
        );
        self.queue.wake.notify_one();
        if let Some(handle) = self.handle.take() {
            drop(handle.join());
        }
    }

    pub fn has_failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

    /// Advance the generation, cancel the running job, and drop queued jobs and
    /// completions; returns the new generation.
    pub fn bump_generation(&self) -> u64 {
        let Ok(mut state) = self.queue.state.lock() else {
            let next = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
            mark_failed(&self.failed, "queue lock poisoned", None);
            self.clear_completions();
            return next;
        };
        let Ok(running) = self.running.lock() else {
            let next = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
            state.jobs.clear();
            mark_failed(&self.failed, "running-job lock poisoned", None);
            drop(state);
            self.clear_completions();
            return next;
        };
        if let Some(flag) = running.as_ref() {
            flag.cancel();
        }
        let next = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        state.jobs.clear();
        drop(running);
        drop(state);
        self.clear_completions();
        next
    }

    fn clear_completions(&self) {
        match self.completions.lock() {
            Ok(mut completions) => completions.clear(),
            Err(_) => mark_failed(&self.failed, "completion lock poisoned", None),
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    pub fn is_busy(&self) -> bool {
        if self.has_failed() {
            return false;
        }
        let queued = if let Ok(state) = self.queue.state.lock() {
            !state.jobs.is_empty()
        } else {
            mark_failed(&self.failed, "queue lock poisoned", None);
            false
        };
        queued || self.busy.load(Ordering::SeqCst) > 0
    }

    /// Whether an undrained completion is waiting; a poisoned lock marks the worker failed
    /// and returns false.
    pub fn has_pending_output(&self) -> bool {
        if let Ok(completions) = self.completions.lock() {
            !completions.is_empty()
        } else {
            mark_failed(&self.failed, "completion lock poisoned", None);
            false
        }
    }

    pub fn submit(&self, mut job: AlignJob) -> bool {
        if self.has_failed() {
            return false;
        }
        let Ok(mut state) = self.queue.state.lock() else {
            mark_failed(&self.failed, "queue lock poisoned", None);
            return false;
        };
        let Ok(running) = self.running.lock() else {
            mark_failed(&self.failed, "running-job lock poisoned", None);
            return false;
        };
        if let Some(flag) = running.as_ref() {
            flag.cancel();
        }
        job.request_id = self.request_sequence.fetch_add(1, Ordering::SeqCst) + 1;
        state.jobs.clear();
        state.jobs.push_back(job);
        drop(running);
        drop(state);
        self.queue.wake.notify_one();
        true
    }

    pub fn drain(&self) -> Vec<AlignCompletion> {
        let current = self.generation();
        let newest_request = self.request_sequence.load(Ordering::SeqCst);
        let Ok(mut completions) = self.completions.lock() else {
            mark_failed(&self.failed, "completion lock poisoned", None);
            return Vec::new();
        };
        let drained: Vec<AlignCompletion> = completions.drain(..).collect();
        drained
            .into_iter()
            .filter(|completion| {
                completion.generation == current && completion.request_id == newest_request
            })
            .collect()
    }
}

impl Drop for AlignWorker {
    fn drop(&mut self) {
        {
            if let Ok(mut state) = self.queue.state.lock() {
                if let Ok(running) = self.running.lock() {
                    if let Some(flag) = running.as_ref() {
                        flag.cancel();
                    }
                } else {
                    mark_failed(&self.failed, "running-job lock poisoned", None);
                }
                state.shutdown = true;
                state.jobs.clear();
            } else if let Ok(running) = self.running.lock()
                && let Some(flag) = running.as_ref()
            {
                flag.cancel();
            }
        }
        self.queue.wake.notify_all();
        if let Some(handle) = self.handle.take() {
            // Joining only reaps the worker; failures are recorded in shared state.
            drop(handle.join());
        }
    }
}

fn run_worker(worker: &WorkerThread) {
    let mut cached = WorkerCache::default();
    loop {
        let (job, cancel, _busy) = {
            let Ok(mut state) = worker.queue.state.lock() else {
                mark_failed(&worker.failed, "queue lock poisoned", None);
                return;
            };
            while state.jobs.is_empty() && !state.shutdown {
                let Ok(next) = worker.queue.wake.wait(state) else {
                    mark_failed(&worker.failed, "queue wait poisoned", None);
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
            let Ok(mut slot) = worker.running.lock() else {
                mark_failed(&worker.failed, "running-job lock poisoned", None);
                return;
            };
            *slot = Some(cancel.clone());
            drop(slot);
            // Create the guard before releasing the queue lock so `is_busy` sees it.
            (job, cancel, BusyGuard::new(&worker.busy))
        };
        let outcome = run_job(&job, &cancel, &mut cached);
        let abandoned = cancel.is_cancelled();

        let Ok(mut slot) = worker.running.lock() else {
            mark_failed(&worker.failed, "running-job lock poisoned", None);
            return;
        };
        *slot = None;
        drop(slot);
        if abandoned {
            continue;
        }
        let Ok(mut published) = worker.completions.lock() else {
            mark_failed(&worker.failed, "completion lock poisoned", None);
            return;
        };
        published.push(AlignCompletion {
            generation: job.generation,
            request_id: job.request_id,
            outcome,
        });
        drop(published);
        if let Some(ctx) = worker.repaint_ctx.as_ref() {
            ctx.request_repaint();
        }
    }
}

fn mark_failed(failed: &AtomicBool, reason: &'static str, detail: Option<String>) {
    if !failed.swap(true, Ordering::AcqRel) {
        if let Some(detail) = detail {
            tracing::error!(reason, detail = %detail, "align worker stopped");
        } else {
            tracing::error!(reason, "align worker stopped");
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

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        return (*message).to_string();
    }
    if let Some(message) = payload.downcast_ref::<String>() {
        return message.clone();
    }
    "non-string panic payload".to_string()
}

#[cfg(test)]
mod tests;
