//! Background execution for Align Scans: one worker thread; a submission replaces the
//! queued job and cancels the running one.

mod job;

#[cfg(any(test, feature = "test-support"))]
mod test_support;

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
    /// Moving point in its layer's local frame, in millimeters.
    pub moving: DVec3,
    /// Moving surface normal in the layer's local frame.
    pub moving_normal: DVec3,
    /// Fixed point in world coordinates, in millimeters.
    pub fixed: DVec3,
    /// Fixed surface normal in world coordinates.
    pub fixed_normal: DVec3,
}

/// Inputs a measurement depends on; the job's settings must agree with
/// `influence_radius_bits` and `orientation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeasureKey {
    /// Geometry id and pose key of the moving scan.
    pub moving: (u64, u64),
    /// Surface key of the fixed scan.
    pub fixed: SurfaceKey,
    /// Markings revision used for the measurement.
    pub mask: u64,
    /// The influence radius, in raw bits so the key compares exactly.
    pub influence_radius_bits: u64,
    /// Normal policy and measured-deviation sign convention.
    pub orientation: Orientation,
}

/// Content key of a fixed surface for measurement caching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurfaceKey {
    /// Geometry id of the fixed mesh.
    pub geometry: u64,
    /// Pose key of the fixed mesh.
    pub pose: u64,
    /// Markings revision of the fixed mask.
    pub markings: u64,
}

/// Kind of background alignment job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignJobKind {
    /// Fit clicked point pairs.
    Align,
    /// Search the surfaces for a better placement.
    Refine,
    /// Measure deviation at the submitted placement.
    Measure,
}

/// One unit of work; moving geometry is local, fixed geometry is world, and `pose` is
/// the placement a deviation measures from.
pub struct AlignJob {
    /// Generation the result belongs to; stale results are dropped.
    pub generation: u64,
    /// Assigned by [`AlignWorker::submit`]; a caller's value is ignored.
    pub request_id: u64,
    /// Which computation the job runs.
    pub kind: AlignJobKind,
    /// Flat xyz positions of the moving mesh in local millimeters.
    pub moving_positions: Arc<Vec<f32>>,
    /// Triangle indices of the moving mesh.
    pub moving_indices: Arc<Vec<u32>>,
    /// The moving mesh was read welded: sample and weigh it by corners.
    pub moving_welded: bool,
    /// Flat xyz positions of the fixed mesh in world millimeters.
    pub fixed_world_positions: Arc<Vec<f32>>,
    /// Triangle indices of the fixed mesh.
    pub fixed_indices: Arc<Vec<u32>>,
    /// Inputs a measurement depends on.
    pub measure_key: MeasureKey,
    /// Placement a deviation measurement measures from.
    pub pose: Rigid,
    /// Authored affine, kept out of the rigid fit so its scale survives.
    pub authored_pose: Affine3A,
    /// Correspondences used by the pair fit.
    pub pairs: Vec<WorldPair>,
    /// Moving-scan exclusion mask, when one is painted.
    pub mask: Option<Arc<Vec<u8>>>,
    /// Masked fixed triangles are left out of the surface index entirely.
    pub fixed_mask: Option<Arc<Vec<u8>>>,
    /// Alignment settings the job runs with.
    pub settings: AlignSettings,
}

/// Why a job produced nothing trustworthy; the panel renders the copy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AlignFailure {
    /// Pair fitting failed with the given rejection.
    Fit(FitRejection),
    /// The fixed scan has no usable surface.
    FixedSurfaceMissing,
    /// The moving scan has no usable surface.
    MovingSurfaceMissing,
    /// No map to show: partial build, canceled job, or no cached map.
    MeasurementUnavailable,
    /// The map does not expose enough rigid motion to confirm the match.
    MeasurementUnobservable,
}

/// Outcome of a finished alignment, refinement or measurement job.
pub enum AlignOutcome {
    /// The clicked pairs were fitted; the pose corrects the submitted placement.
    Aligned {
        /// Rigid correction to apply to the submitted placement.
        correction: Rigid,
        /// Zero-based indices of pairs the fit rejected.
        rejected: Vec<u32>,
    },
    /// A surface search finished, best pose first, each correcting the submitted placement.
    Candidates(AlignmentSearchResult),
    /// The job inputs failed validation.
    InvalidInput(AlignmentInputError),
    /// A deviation measurement finished.
    Measured {
        /// sRGB RGBA per moving vertex, in submitted position order.
        colors: Vec<[u8; RGBA_CHANNELS]>,
        /// Deviation statistics for the measured pair.
        stats: DeviationStats,
        /// Observability of the rigid motion, when computed.
        seen: Option<Observability>,
        /// Display scale the colors were painted at, in mm.
        scale_mm: f64,
    },
    /// The job failed.
    Failed {
        /// Why the job produced no trustworthy result.
        rejection: AlignFailure,
    },
}

/// Finished job result tagged with its generation and request id.
pub struct AlignCompletion {
    /// Generation the job was submitted under.
    pub generation: u64,
    /// Worker-assigned id of the submitted job.
    pub request_id: u64,
    /// What the job produced.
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

/// Handle to the background alignment worker thread.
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
    /// Start a worker that repaints `repaint_ctx` when results land or it fails.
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

    /// Whether the worker thread stopped and cannot take jobs.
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

    /// Current generation counter used to reject results from older jobs.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// Whether a job is queued or running; false once the worker has failed.
    pub fn is_busy(&self) -> bool {
        if self.has_failed() {
            return false;
        }
        let Ok(state) = self.queue.state.lock() else {
            mark_failed(&self.failed, "queue lock poisoned", None);
            return false;
        };
        !state.jobs.is_empty() || self.busy.load(Ordering::SeqCst) > 0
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

    /// Replace queued work with `job` and cancel the running job; false once failed.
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

    /// Take completions for the current generation and newest request, dropping others.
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
        let (job, cancel, busy_guard) = {
            let Ok(mut state) = worker.queue.state.lock() else {
                mark_failed(&worker.failed, "queue lock poisoned", None);
                worker.queue.wake.notify_all();
                return;
            };
            while state.jobs.is_empty() && !state.shutdown {
                let Ok(next) = worker.queue.wake.wait(state) else {
                    mark_failed(&worker.failed, "queue wait poisoned", None);
                    worker.queue.wake.notify_all();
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
                worker.queue.wake.notify_all();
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
            finish_busy(worker, busy_guard);
            return;
        };
        *slot = None;
        drop(slot);
        if abandoned {
            finish_busy(worker, busy_guard);
            continue;
        }
        let Ok(mut published) = worker.completions.lock() else {
            mark_failed(&worker.failed, "completion lock poisoned", None);
            finish_busy(worker, busy_guard);
            return;
        };
        published.push(AlignCompletion {
            generation: job.generation,
            request_id: job.request_id,
            outcome,
        });
        drop(published);
        finish_busy(worker, busy_guard);
        if let Some(ctx) = worker.repaint_ctx.as_ref() {
            ctx.request_repaint();
        }
    }
}

fn finish_busy(worker: &WorkerThread, busy_guard: BusyGuard) {
    let _state = worker.queue.state.lock().ok();
    drop(busy_guard);
    worker.queue.wake.notify_all();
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
