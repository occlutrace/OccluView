//! Background execution for Align Scans.
//!
//! One worker thread. A submission replaces the queued job and cancels the running
//! one; results from an older generation or superseded request are discarded.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

use eframe::egui;
use glam::{Affine3A, DAffine3, DVec3};
use occluview_align::{
    bounds_of, deviation, deviation_colors, deviation_stats, display_map_cancellable, fit_pairs,
    observability, search_alignment, AlignmentInput, AlignmentInputError, AlignmentSearchResult,
    CancelFlag, DeviationMap, DeviationStats, FitBounds, FitRejection, MeshInput, Observability,
    Orientation, Rigid, SearchControl, Soup, SurfaceIndex, MAX_PAIRS,
};
use occluview_geometry::surface::{BuildOutcome, GeometryControl};

use super::settings::AlignSettings;

/// One correspondence: the moving point and normal in the layer's local frame,
/// the fixed point and normal in world.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WorldPair {
    pub(crate) moving: DVec3,
    pub(crate) moving_normal: DVec3,
    pub(crate) fixed: DVec3,
    pub(crate) fixed_normal: DVec3,
}

/// Inputs a measurement depends on; equal keys may reuse a cached map.
/// The job's settings must agree with `influence_radius_bits` and `orientation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MeasureKey {
    /// Moving mesh geometry id and pose key.
    pub(crate) moving: (u64, u64),
    /// Identity of the fixed surface.
    pub(crate) fixed: SurfaceKey,
    /// Markings revision that shaped the moving-side mask.
    pub(crate) mask: u64,
    /// The reach, in raw bits so the key compares exactly.
    pub(crate) influence_radius_bits: u64,
    /// Sign convention of the measured deviation.
    pub(crate) orientation: Orientation,
}

/// Identity of the fixed surface: mesh geometry id, pose key, and markings revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SurfaceKey {
    /// Mesh geometry id.
    pub(crate) geometry: u64,
    /// Hash of the world pose.
    pub(crate) pose: u64,
    /// Markings revision that shaped the fixed mask.
    pub(crate) markings: u64,
}

/// What a job computes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AlignJobKind {
    Align,
    Refine,
    Measure,
}

/// One unit of work for the worker thread; moving geometry is in the layer's local
/// frame, fixed geometry in world, and `pose` is the placement a deviation measures from.
pub(crate) struct AlignJob {
    pub(crate) generation: u64,
    /// Assigned by [`AlignWorker::submit`]; a caller's value is ignored.
    pub(crate) request_id: u64,
    pub(crate) kind: AlignJobKind,
    pub(crate) moving_positions: Arc<Vec<f32>>,
    pub(crate) moving_indices: Arc<Vec<u32>>,
    pub(crate) fixed_world_positions: Arc<Vec<f32>>,
    pub(crate) fixed_indices: Arc<Vec<u32>>,
    pub(crate) measure_key: MeasureKey,
    pub(crate) pose: Rigid,
    /// Authored affine, kept out of the rigid fit so its scale survives.
    pub(crate) authored_pose: Affine3A,
    pub(crate) pairs: Vec<WorldPair>,
    pub(crate) mask: Option<Arc<Vec<u8>>>,
    /// Masked fixed triangles are left out of the surface index entirely.
    pub(crate) fixed_mask: Option<Arc<Vec<u8>>>,
    pub(crate) settings: AlignSettings,
}

/// Why a job produced nothing trustworthy; the panel renders the copy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum AlignFailure {
    Fit(FitRejection),
    FixedSurfaceMissing,
    MovingSurfaceMissing,
    /// No map to show: the surface build was partial, the job was cancelled, or no
    /// cached map was available.
    MeasurementUnavailable,
    /// The map does not expose enough rigid motion to confirm the match.
    MeasurementUnobservable,
}

pub(crate) enum AlignOutcome {
    /// The clicked pairs were fitted; the pose corrects the submitted placement.
    Aligned {
        correction: Rigid,
        rejected: Vec<u32>,
    },
    /// A surface search finished, best pose first, each correcting the submitted placement.
    Candidates(AlignmentSearchResult),
    InvalidInput(AlignmentInputError),
    Measured {
        /// One sRGB RGBA color per moving vertex, in submitted position order.
        colors: Vec<[u8; 4]>,
        stats: DeviationStats,
        seen: Option<Observability>,
        /// Display scale the colors were painted at, in millimeters.
        scale_mm: f64,
    },
    Failed {
        rejection: AlignFailure,
    },
}

pub(crate) struct AlignCompletion {
    pub(crate) generation: u64,
    pub(crate) request_id: u64,
    pub(crate) outcome: AlignOutcome,
}

struct QueueState {
    jobs: VecDeque<AlignJob>,
    shutdown: bool,
}

struct JobQueue {
    /// Queued jobs and the shutdown flag. Lock order: this mutex, then the worker's
    /// running-job slot; both are released before completions.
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

/// Handle to the Align worker thread: at most one queued job and one running job.
pub(crate) struct AlignWorker {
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
    #[cfg(test)]
    pub(crate) fn spawn() -> Self {
        Self::spawn_inner(None)
    }

    pub(crate) fn spawn_with_repaint(repaint_ctx: egui::Context) -> Self {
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
                if thread_state.failed.load(Ordering::Acquire) {
                    if let Some(ctx) = thread_state.repaint_ctx.as_ref() {
                        ctx.request_repaint();
                    }
                }
            })
            .map_err(|error| {
                mark_failed(&failed, "thread spawn failed", Some(error.to_string()));
            })
            .ok();
        if handle.is_none() {
            if let Some(ctx) = repaint_ctx.as_ref() {
                ctx.request_repaint();
            }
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

    /// Publish a completion as if the worker thread had produced it. Test-only.
    #[cfg(test)]
    pub(crate) fn publish_for_tests(&self, generation: u64, outcome: AlignOutcome) {
        let request_id = self.request_sequence.load(Ordering::SeqCst);
        if let Ok(mut published) = self.completions.lock() {
            published.push(AlignCompletion {
                generation,
                request_id,
                outcome,
            });
        }
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::panic)]
    pub(crate) fn poison_queue_for_tests(&mut self) {
        let queue = Arc::clone(&self.queue);
        let _ = thread::spawn(move || {
            let _guard = queue.state.lock().expect("queue lock before poisoning");
            panic!("poison the align worker queue");
        })
        .join();
        self.queue.wake.notify_one();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }

    /// Whether the worker stopped on a terminal error; a failed worker accepts no job.
    pub(crate) fn has_failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

    /// Move to a new generation, cancelling the running job and dropping the queue and
    /// completions, so every result still in flight is discarded. Returns the new generation.
    pub(crate) fn bump_generation(&self) -> u64 {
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

    /// Current generation; a completion from another generation is discarded.
    pub(crate) fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// Whether anything is queued or running. A failed worker is never busy.
    pub(crate) fn is_busy(&self) -> bool {
        if self.has_failed() {
            return false;
        }
        let queued = self
            .queue
            .state
            .lock()
            .is_ok_and(|state| !state.jobs.is_empty());
        queued || self.busy.load(Ordering::SeqCst) > 0
    }

    /// Whether an undrained completion is waiting. A poisoned lock marks the worker
    /// failed and reports none, so the caller stops polling.
    pub(crate) fn has_pending_output(&self) -> bool {
        if let Ok(completions) = self.completions.lock() {
            !completions.is_empty()
        } else {
            mark_failed(&self.failed, "completion lock poisoned", None);
            false
        }
    }

    /// Queue the newest job and cancel older queued or running requests.
    pub(crate) fn submit(&self, mut job: AlignJob) -> bool {
        if self.has_failed() {
            return false;
        }
        // Hold queue then running, the order the worker uses, so a popped job's token is visible.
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

    /// Take the completions of the newest request in the current generation; older ones are dropped.
    pub(crate) fn drain(&self) -> Vec<AlignCompletion> {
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
            } else if let Ok(running) = self.running.lock() {
                if let Some(flag) = running.as_ref() {
                    flag.cancel();
                }
            }
        }
        self.queue.wake.notify_all();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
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

/// Record a terminal worker failure once and log the detail.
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

/// Results kept between Measure jobs, each tagged with the inputs it depends on.
#[derive(Default)]
struct WorkerCache {
    /// Fixed surface index, rebuilt when its key changes.
    surface: Option<(SurfaceKey, SurfaceIndex)>,
    /// Raw deviation map; the statistics come from it.
    measured: Option<(MeasureKey, DeviationMap)>,
    /// Softened display copy; the colors come from it.
    shown: Option<(MeasureKey, DeviationMap)>,
    /// Statistics with the tolerance bits they were computed for.
    summary: Option<(MeasureKey, u64, DeviationStats)>,
    /// Observability estimate for the cached map.
    seen: Option<(MeasureKey, Option<Observability>)>,
}

fn run_job(job: &AlignJob, cancel: &CancelFlag, cached: &mut WorkerCache) -> AlignOutcome {
    match job.kind {
        AlignJobKind::Align => align_from_pairs(job),
        AlignJobKind::Refine => execute_search(job, cancel),
        AlignJobKind::Measure => measure(job, cancel, cached),
    }
}

fn measure(job: &AlignJob, cancel: &CancelFlag, cached: &mut WorkerCache) -> AlignOutcome {
    let moving = Soup {
        positions: &job.moving_positions,
        indices: &job.moving_indices,
        mask: job.mask.as_ref().map(|mask| mask.as_slice()),
    };

    // Recoloring changes only the display, so reuse the cached map.
    if cached
        .measured
        .as_ref()
        .is_some_and(|(key, _)| *key == job.measure_key)
    {
        return recolor(job, cached);
    }

    let index = match surface_index(&mut cached.surface, job, cancel) {
        Ok(index) => index,
        Err(rejection) => return AlignOutcome::Failed { rejection },
    };

    let map = deviation(moving, index, job.pose, &job.settings.deviation(), cancel);
    if cancel.is_cancelled() {
        return AlignOutcome::Failed {
            rejection: AlignFailure::MeasurementUnavailable,
        };
    }
    let seen = observability(moving, index, job.pose, &job.settings.deviation(), cancel);
    if cancel.is_cancelled() {
        return AlignOutcome::Failed {
            rejection: AlignFailure::MeasurementUnavailable,
        };
    }
    let Some(shown) = display_map_cancellable(&map, moving, cancel) else {
        return AlignOutcome::Failed {
            rejection: AlignFailure::MeasurementUnavailable,
        };
    };
    if cancel.is_cancelled() {
        return AlignOutcome::Failed {
            rejection: AlignFailure::MeasurementUnavailable,
        };
    }
    cached.shown = Some((job.measure_key, shown));
    cached.measured = Some((job.measure_key, map));
    cached.summary = None;
    cached.seen = Some((job.measure_key, seen));
    recolor(job, cached)
}

fn recolor(job: &AlignJob, cached: &mut WorkerCache) -> AlignOutcome {
    let Some((_, map)) = cached.measured.as_ref() else {
        return AlignOutcome::Failed {
            rejection: AlignFailure::MeasurementUnavailable,
        };
    };
    let tolerance = job.settings.tolerance_mm.to_bits();
    let stats = match cached.summary {
        Some((key, at, stats)) if key == job.measure_key && at == tolerance => stats,
        _ => {
            let stats = deviation_stats(map, job.settings.tolerance_mm);
            cached.summary = Some((job.measure_key, tolerance, stats));
            stats
        }
    };
    let seen = cached
        .seen
        .and_then(|(key, seen)| (key == job.measure_key).then_some(seen))
        .flatten();
    // The colors come from the softened display copy; the numbers stay on the raw map.
    let shown = cached
        .shown
        .as_ref()
        .filter(|(key, _)| *key == job.measure_key)
        .map_or(map, |(_, shown)| shown);
    color_outcome(shown, job, stats, seen)
}

/// Turn a finished map into the measured outcome, or refuse it when a summary
/// exists without an observability estimate.
fn color_outcome(
    map: &DeviationMap,
    job: &AlignJob,
    stats: DeviationStats,
    seen: Option<Observability>,
) -> AlignOutcome {
    if stats.summary.is_some() && seen.is_none() {
        return AlignOutcome::Failed {
            rejection: AlignFailure::MeasurementUnobservable,
        };
    }
    let ramp = job.settings.ramp();
    AlignOutcome::Measured {
        colors: deviation_colors(map, &ramp),
        stats,
        seen,
        scale_mm: ramp.scale_mm,
    }
}

/// A built fixed-surface index, or the reason the lookup produced none.
///
/// `Empty` means the scan has nothing usable; a `Partial` build, such as a
/// failed allocation, leaves an index unusable for a deviation map.
fn surface_outcome(outcome: BuildOutcome<SurfaceIndex>) -> Result<SurfaceIndex, AlignFailure> {
    match outcome {
        BuildOutcome::Complete(index) => Ok(index),
        BuildOutcome::Empty => Err(AlignFailure::FixedSurfaceMissing),
        BuildOutcome::Partial { .. } => Err(AlignFailure::MeasurementUnavailable),
    }
}

/// Cached fixed-surface index, rebuilt on a key change; a cancelled or partial build is dropped.
fn surface_index<'a>(
    cached: &'a mut Option<(SurfaceKey, SurfaceIndex)>,
    job: &AlignJob,
    cancel: &CancelFlag,
) -> Result<&'a SurfaceIndex, AlignFailure> {
    if cancel.is_cancelled() {
        return Err(AlignFailure::MeasurementUnavailable);
    }
    if cached.as_ref().is_none_or(|(key, _)| *key != job.measure_key.fixed) {
        let built = surface_outcome(SurfaceIndex::build_controlled(
            Soup {
                positions: &job.fixed_world_positions,
                indices: &job.fixed_indices,
                mask: job.fixed_mask.as_ref().map(|mask| mask.as_slice()),
            },
            DAffine3::IDENTITY,
            &GeometryControl::cancellable(cancel.clone()),
        ))?;
        if cancel.is_cancelled() {
            return Err(AlignFailure::MeasurementUnavailable);
        }
        *cached = Some((job.measure_key.fixed, built));
    }
    cached
        .as_ref()
        .map(|(_, index)| index)
        .ok_or(AlignFailure::MeasurementUnavailable)
}

/// Fit the clicked pairs after mapping moving points and normals to world with the authored pose.
fn align_from_pairs(job: &AlignJob) -> AlignOutcome {
    let moving = Soup {
        positions: &job.moving_positions,
        indices: &job.moving_indices,
        mask: job.mask.as_ref().map(|mask| mask.as_slice()),
    };
    if job.pairs.len() > MAX_PAIRS {
        return AlignOutcome::Failed {
            rejection: AlignFailure::Fit(FitRejection::TooManyPairs {
                have: job.pairs.len(),
                max: MAX_PAIRS,
            }),
        };
    }
    let placed = job.authored_pose.as_daffine3();
    let facing = placed.matrix3.inverse().transpose();
    let moving_points: Vec<DVec3> = job
        .pairs
        .iter()
        .map(|pair| placed.transform_point3(pair.moving))
        .collect();
    let fixed_points: Vec<DVec3> = job.pairs.iter().map(|pair| pair.fixed).collect();
    let moving_normals: Vec<DVec3> = job
        .pairs
        .iter()
        .map(|pair| (facing * pair.moving_normal).normalize_or_zero())
        .collect();
    let fixed_normals: Vec<DVec3> = job.pairs.iter().map(|pair| pair.fixed_normal).collect();
    let fixed_soup = Soup {
        positions: &job.fixed_world_positions,
        indices: &job.fixed_indices,
        mask: job.fixed_mask.as_ref().map(|mask| mask.as_slice()),
    };
    let Some((moving_center, moving_extent)) = bounds_of(moving) else {
        return AlignOutcome::Failed {
            rejection: AlignFailure::MovingSurfaceMissing,
        };
    };
    let Some((fixed_center, fixed_extent)) = bounds_of(fixed_soup) else {
        return AlignOutcome::Failed {
            rejection: AlignFailure::FixedSurfaceMissing,
        };
    };
    let placed_scale = placed
        .matrix3
        .x_axis
        .length()
        .max(placed.matrix3.y_axis.length())
        .max(placed.matrix3.z_axis.length());
    let bounds = FitBounds {
        moving_center: placed.transform_point3(moving_center),
        moving_extent: moving_extent * placed_scale,
        fixed_center,
        fixed_extent,
    };

    match fit_pairs(
        &moving_points,
        &fixed_points,
        Some((&moving_normals, &fixed_normals)),
        &bounds,
    ) {
        Ok(fit) => AlignOutcome::Aligned {
            correction: fit.rigid,
            rejected: fit.rejected,
        },
        Err(rejection) => AlignOutcome::Failed {
            rejection: AlignFailure::Fit(rejection),
        },
    }
}

/// Best fit: search the full surface from the authored placement; the clicked pairs are not used.
fn execute_search(job: &AlignJob, cancel: &CancelFlag) -> AlignOutcome {
    let input = AlignmentInput {
        moving: MeshInput {
            soup: Soup {
                positions: &job.moving_positions,
                indices: &job.moving_indices,
                mask: job.mask.as_deref().map(Vec::as_slice),
            },
            world_from_local: job.authored_pose.as_daffine3(),
            revision: job.measure_key.moving.0,
        },
        fixed: MeshInput {
            soup: Soup {
                positions: &job.fixed_world_positions,
                indices: &job.fixed_indices,
                mask: job.fixed_mask.as_deref().map(Vec::as_slice),
            },
            world_from_local: DAffine3::IDENTITY,
            revision: job.measure_key.fixed.geometry,
        },
        landmarks: &[],
        seeds: &[],
    };
    let settings = job.settings.search();
    match search_alignment(
        &input,
        &settings,
        &SearchControl::new(cancel.clone(), settings.wall_limit),
    ) {
        Ok(result) => AlignOutcome::Candidates(result),
        Err(error) => AlignOutcome::InvalidInput(error),
    }
}

#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;
