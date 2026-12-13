//! Background execution for Align Scans.
//!
//! Heavy alignment and deviation work runs off the UI thread. Completions from
//! an older generation or a superseded request are discarded.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

use eframe::egui;
use glam::DVec3;
use occluview_align::{
    deviation, deviation_stats, display_map_cancellable, fit_pairs, observability, ramp_color,
    CancelFlag, DeviationMap, DeviationSettings, DeviationStats, FitBounds, FitRejection,
    Observability, Orientation, RampMode, RampSettings, Rigid, Soup, SurfaceIndex, Validity,
    MAX_PAIRS, NO_DATA_COLOR,
};
use rayon::prelude::{IndexedParallelIterator, IntoParallelRefIterator, ParallelIterator};

/// Largest display range value; larger deviations paint at the hot end.
pub(crate) const DISPLAY_MAX_MM: f64 = 0.10;
/// Initial cool end of the display range, in millimetres.
pub(crate) const DISPLAY_MIN_MM: f64 = 0.0;
/// Absolute zero of the operator-controlled display range.
pub(crate) const WORKING_SCALE_MIN_MM: f64 = 0.0;
/// Initial nominal tolerance band, in millimetres.
pub(crate) const DEFAULT_TOLERANCE_MM: f64 = 0.01;

/// Operator-facing knobs, in the operator's units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AlignSettings {
    pub(crate) influence_radius_mm: f64,
    pub(crate) orientation: Orientation,
    pub(crate) scale_mm: f64,
    pub(crate) min_display_mm: f64,
    /// Tolerance band the statistics report, in millimetres.
    pub(crate) tolerance_mm: f64,
    /// Steps per side for a banded ramp; `None` is continuous.
    pub(crate) bands: Option<u32>,
    pub(crate) ramp_mode: RampMode,
    pub(crate) show_deviation: bool,
}

impl Default for AlignSettings {
    fn default() -> Self {
        Self {
            // Allow a roughly placed mesh to find the other surface.
            influence_radius_mm: 2.0,
            orientation: Orientation::Match,
            scale_mm: DISPLAY_MAX_MM,
            min_display_mm: DISPLAY_MIN_MM,
            tolerance_mm: DEFAULT_TOLERANCE_MM,
            bands: None,
            ramp_mode: RampMode::Magnitude,
            show_deviation: true,
        }
    }
}

impl AlignSettings {
    fn search(self) -> occluview_align::SearchSettings {
        use occluview_align::{NormalPolicy, SearchSettings};
        SearchSettings {
            normal_policy: match self.orientation {
                Orientation::Match => NormalPolicy::Match,
                Orientation::Inverted => NormalPolicy::Opposed,
                Orientation::Ignored => NormalPolicy::Unsigned,
            },
            ..SearchSettings::default()
        }
    }

    fn deviation(self) -> DeviationSettings {
        DeviationSettings {
            influence_radius_mm: self.influence_radius_mm,
            orientation: self.orientation,
        }
    }

    /// Display range in millimetres, clamped to the working maximum; NaN falls back
    /// to the default.
    pub(crate) fn display_limits(self) -> (f64, f64) {
        let scale_mm = if self.scale_mm.is_nan() {
            DISPLAY_MAX_MM
        } else {
            self.scale_mm
        }
        .clamp(WORKING_SCALE_MIN_MM, DISPLAY_MAX_MM);
        let min_mm = if self.min_display_mm.is_nan() {
            DISPLAY_MIN_MM
        } else {
            self.min_display_mm
        }
        .clamp(WORKING_SCALE_MIN_MM, scale_mm);
        (min_mm, scale_mm)
    }

    fn ramp(self) -> RampSettings {
        let (min_mm, scale_mm) = self.display_limits();
        RampSettings {
            min_mm,
            scale_mm,
            tolerance_mm: self.tolerance_mm,
            bands: None,
            mode: self.ramp_mode,
        }
    }
}

/// Whether a settings edit makes a landed fit's map stale.
pub(crate) fn fit_inputs_changed(before: AlignSettings, after: AlignSettings) -> bool {
    before.influence_radius_mm.to_bits() != after.influence_radius_mm.to_bits()
        || before.orientation != after.orientation
}

/// One correspondence: moving point in its layer's local frame, fixed point in world.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WorldPair {
    pub(crate) moving: DVec3,
    pub(crate) moving_normal: DVec3,
    pub(crate) fixed: DVec3,
    pub(crate) fixed_normal: DVec3,
}

/// Inputs that determine a deviation map; display-only settings are excluded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MeasureKey {
    pub(crate) moving: (u64, u64),
    pub(crate) fixed: SurfaceKey,
    pub(crate) mask: u64,
    /// The reach, in raw bits so the key compares exactly.
    pub(crate) influence_radius_bits: u64,
    pub(crate) orientation: Orientation,
}

/// Identity of a built surface index: source geometry, pose and markings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SurfaceKey {
    pub(crate) geometry: u64,
    pub(crate) pose: u64,
    pub(crate) markings: u64,
}

/// What a job asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AlignJobKind {
    Align,
    /// Seat the surfaces with ICP.
    Refine,
    Measure,
}

/// Everything one job needs; geometry is borrowed through `Arc`.
pub(crate) struct AlignJob {
    pub(crate) generation: u64,
    /// Assigned by [`AlignWorker::submit`]; a caller's value is ignored.
    pub(crate) request_id: u64,
    pub(crate) kind: AlignJobKind,
    pub(crate) moving_positions: Arc<Vec<f32>>,
    pub(crate) moving_indices: Arc<Vec<u32>>,
    pub(crate) fixed_world_positions: Arc<Vec<f32>>,
    pub(crate) fixed_indices: Arc<Vec<u32>>,
    pub(crate) fixed_key: SurfaceKey,
    pub(crate) measure_key: MeasureKey,
    pub(crate) pose: Rigid,
    /// Authored affine, kept out of the rigid fit so its scale survives.
    pub(crate) authored_pose: glam::Affine3A,
    pub(crate) pairs: Vec<WorldPair>,
    pub(crate) mask: Option<Arc<Vec<u8>>>,
    /// Masked fixed triangles are left out of the surface index entirely.
    pub(crate) fixed_mask: Option<Arc<Vec<u8>>>,
    pub(crate) settings: AlignSettings,
}

/// Why a job produced nothing trustworthy. Domain data only; the panel renders
/// the copy from the typed reason.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum AlignFailure {
    Fit(FitRejection),
    FixedSurfaceMissing,
    MovingSurfaceMissing,
    MeasurementUnavailable,
    /// The map does not expose enough rigid motion to confirm the match.
    MeasurementUnobservable,
}

/// What a finished job produced.
pub(crate) enum AlignOutcome {
    /// The clicked pairs were fitted; the pose corrects the submitted placement.
    Aligned {
        correction: Rigid,
        rejected: Vec<u32>,
    },
    /// A surface search finished, best pose first; each pose corrects the
    /// submitted placement.
    Candidates(occluview_align::AlignmentSearchResult),
    InvalidInput(occluview_align::AlignmentInputError),
    Measured {
        colors: Vec<[u8; 4]>,
        stats: DeviationStats,
        seen: Option<Observability>,
        /// Display scale the colours were painted at, in millimetres; the panel
        /// adopts it for its legend.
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
    state: Mutex<QueueState>,
    wake: Condvar,
}

/// Shared state used by the background thread as one unit.
struct WorkerThread {
    queue: Arc<JobQueue>,
    completions: Arc<Mutex<Vec<AlignCompletion>>>,
    running: Arc<Mutex<Option<CancelFlag>>>,
    busy: Arc<AtomicU64>,
    failed: Arc<AtomicBool>,
    repaint_ctx: Option<egui::Context>,
}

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
    /// Start the worker thread.
    #[cfg(test)]
    pub(crate) fn spawn() -> Self {
        Self::spawn_inner(None)
    }

    /// Start a worker that wakes the UI when it publishes a result or fails. The
    /// notification closes the idle loop race.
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

    /// Poison this worker's queue the way a panicking job does. Test-only.
    ///
    /// The real failure path is a panic inside the worker thread.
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

    /// Whether this worker can still accept or publish work.
    pub(crate) fn has_failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

    /// Move to a new generation, so every result still in flight is discarded.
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

    /// Clear results from before the generation moved.
    fn clear_completions(&self) {
        match self.completions.lock() {
            Ok(mut completions) => completions.clear(),
            Err(_) => mark_failed(&self.failed, "completion lock poisoned", None),
        }
    }

    /// The generation new jobs should carry.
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

    /// Whether a finished result is waiting for the UI to drain it. Separate from
    /// `is_busy`, so an unapplied result does not read as computation.
    pub(crate) fn has_pending_output(&self) -> bool {
        if let Ok(completions) = self.completions.lock() {
            !completions.is_empty()
        } else {
            mark_failed(&self.failed, "completion lock poisoned", None);
            true
        }
    }

    /// Queue the newest job and cancel older queued or running requests; a stale
    /// kind must not land after a newer one.
    pub(crate) fn submit(&self, mut job: AlignJob) -> bool {
        if self.has_failed() {
            return false;
        }
        // Hold queue then running, the order the worker uses, so a popped job's
        // token is already visible here.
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

    /// Take every completion that still belongs to the current generation.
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

/// The worker loop: take a job, run it, publish the outcome.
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
            // Create the guard before releasing the queue lock so `is_busy` never
            // sees neither queued work nor a running job.
            (job, cancel, BusyGuard::new(&worker.busy))
        };
        let outcome = run_job(&job, &cancel, &mut cached);
        // Cancelled stages may return valid but unusable values.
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

/// Record a terminal worker failure once and log the detail; the panel shows its
/// own localized status.
fn mark_failed(failed: &AtomicBool, reason: &'static str, detail: Option<String>) {
    if !failed.swap(true, Ordering::AcqRel) {
        if let Some(detail) = detail {
            tracing::error!(reason, detail = %detail, "align worker stopped");
        } else {
            tracing::error!(reason, "align worker stopped");
        }
    }
}

/// Panic-safe hold on the busy counter for the panel spinner and session-end
/// check, created before a job runs.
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

/// Geometry-derived results cached between jobs.
#[derive(Default)]
struct WorkerCache {
    /// The fixed surface's spatial index, and the surface it was built for.
    surface: Option<(SurfaceKey, SurfaceIndex)>,
    /// The last deviation map, and the measurement it belongs to.
    measured: Option<(MeasureKey, DeviationMap)>,
    /// That map as painted, calmed of single-vertex noise, made once per
    /// measurement.
    shown: Option<(MeasureKey, DeviationMap)>,
    /// The last summary, and the measurement and tolerance it was taken at.
    summary: Option<(MeasureKey, u64, DeviationStats)>,
    /// What that measurement could see; independent of the ramp and tolerance.
    seen: Option<(MeasureKey, Option<Observability>)>,
}

/// Run one job.
fn run_job(job: &AlignJob, cancel: &CancelFlag, cached: &mut WorkerCache) -> AlignOutcome {
    let moving = Soup {
        positions: &job.moving_positions,
        indices: &job.moving_indices,
        mask: job.mask.as_ref().map(|mask| mask.as_slice()),
    };

    match job.kind {
        AlignJobKind::Align => return align_from_pairs(job, moving),
        AlignJobKind::Refine => return execute_search(job, cancel),
        AlignJobKind::Measure => {}
    }

    // Re-colouring changes only the display, so reuse the cached map.
    if cached
        .measured
        .as_ref()
        .is_some_and(|(key, _)| *key == job.measure_key)
    {
        return recolor(job, cached);
    }

    let Some(index) = surface_index(&mut cached.surface, job, cancel) else {
        return AlignOutcome::Failed {
            rejection: if cancel.is_cancelled() {
                AlignFailure::MeasurementUnavailable
            } else {
                AlignFailure::FixedSurfaceMissing
            },
        };
    };

    let map = deviation(moving, index, job.pose, &job.settings.deviation(), cancel);
    if cancel.is_cancelled() {
        return AlignOutcome::Failed {
            rejection: AlignFailure::MeasurementUnavailable,
        };
    }
    // A cancelled map must not reach the cache or later re-colouring.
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

/// Colour the cached map, reusing the summary while the tolerance holds.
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
    // The colours come from the calmed copy; the numbers stay on the raw map.
    let shown = cached
        .shown
        .as_ref()
        .filter(|(key, _)| *key == job.measure_key)
        .map_or(map, |(_, shown)| shown);
    paint(shown, job, stats, seen)
}

/// Turn a map and its summary into the colours the panel will show.
fn paint(
    map: &DeviationMap,
    job: &AlignJob,
    stats: DeviationStats,
    seen: Option<Observability>,
) -> AlignOutcome {
    // Refuse colours only when a summary exists and observability is `None`; a
    // weak blind direction is a warning, not a rejection.
    if stats.summary.is_some() && seen.is_none() {
        return AlignOutcome::Failed {
            rejection: AlignFailure::MeasurementUnobservable,
        };
    }
    // The fit and measurement cannot change the operator's display range.
    let ramp = job.settings.ramp();
    AlignOutcome::Measured {
        colors: color_map(map, &ramp),
        stats,
        seen,
        scale_mm: ramp.scale_mm,
    }
}

/// One RGBA per map entry, grey wherever there is no measurement.
fn color_map(map: &DeviationMap, ramp: &RampSettings) -> Vec<[u8; 4]> {
    map.signed_mm
        .par_iter()
        .zip(map.validity.par_iter())
        .map(|(value, state)| {
            // Non-finite readings grey out, matching deviation_colors.
            if *state == Validity::Measured && value.is_finite() {
                ramp_color(f64::from(*value), ramp)
            } else {
                NO_DATA_COLOR
            }
        })
        .collect()
}

/// The fixed surface's index, built once and reused while its key holds.
fn surface_index<'a>(
    cached: &'a mut Option<(SurfaceKey, SurfaceIndex)>,
    job: &AlignJob,
    cancel: &CancelFlag,
) -> Option<&'a SurfaceIndex> {
    if cancel.is_cancelled() {
        return None;
    }
    if cached.as_ref().is_none_or(|(key, _)| *key != job.fixed_key) {
        use occluview_geometry::surface::{BuildOutcome, GeometryControl};
        let built = match SurfaceIndex::build_controlled(
            Soup {
                positions: &job.fixed_world_positions,
                indices: &job.fixed_indices,
                mask: job.fixed_mask.as_ref().map(|mask| mask.as_slice()),
            },
            glam::DAffine3::IDENTITY,
            &GeometryControl::cancellable(cancel.clone()),
        ) {
            BuildOutcome::Complete(index) => index,
            BuildOutcome::Partial { .. } | BuildOutcome::Empty => return None,
        };
        // Only a complete, uncancelled build may replace the cache.
        if cancel.is_cancelled() {
            return None;
        }
        *cached = Some((job.fixed_key, built));
    }
    cached.as_ref().map(|(_, index)| index)
}

/// Fit the clicked pairs in closed form, with no surface search. Both point sets
/// are fitted in world through the submitted placement, so the result corrects
/// that placement.
fn align_from_pairs(job: &AlignJob, moving: Soup<'_>) -> AlignOutcome {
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
    // Missing bounds are reported instead of inventing an overlap allowance.
    let Some((moving_center, moving_extent)) = occluview_align::bounds_of(moving) else {
        return AlignOutcome::Failed {
            rejection: AlignFailure::MovingSurfaceMissing,
        };
    };
    let Some((fixed_center, fixed_extent)) = occluview_align::bounds_of(fixed_soup) else {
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

/// Search the two surfaces for poses that seat one on the other.
fn execute_search(job: &AlignJob, cancel: &CancelFlag) -> AlignOutcome {
    use occluview_align::{AlignmentInput, MeshInput, SearchControl};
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
            world_from_local: glam::DAffine3::IDENTITY,
            revision: job.fixed_key.geometry,
        },
        landmarks: &[],
        seeds: &[],
    };
    let settings = job.settings.search();
    match occluview_align::search_alignment(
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
