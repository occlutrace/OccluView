//! Bounded command queue and background worker for interactive sculpting.
//!
//! The frame thread submits brush commands and drains topology deltas, sparse
//! updates and completions; the kernel never runs on the frame thread.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock, TryLockError};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use glam::{Affine3A, DVec3, Vec3};

use occluview_core::{Mesh, SceneMeshId, Vertex};
use occluview_render::{PreparedSceneTopology, SculptTopologyDelta};

use crate::sculpt::kernel::BrushRayStep;
#[cfg(test)]
use crate::sculpt::kernel::{BrushMode, BrushStroke, DabDose};
use crate::sculpt::tool::SculptSession;
#[cfg(test)]
use crate::sculpt::tool::SculptTip;

mod queue;
mod run;

use queue::SculptCommandQueue;
use run::{panic_message, run_worker};

#[cfg(test)]
mod test_api;

/// Bound on ray samples queued for one open stroke.
const MAX_RAY_STEPS_PER_STROKE: usize = 4;

/// Bound on queued commands; the last slot is reserved for Finish.
const MAX_QUEUED_COMMANDS: usize = 64;

/// Completions buffered between frames; the worker waits when full.
const MAX_PENDING_COMPLETIONS: usize = 2;

/// Vertex ids buffered between frames; overflow forces a full sync.
const MAX_PENDING_TOUCHED_VERTICES: usize = 250_000;

/// Dirty pick triangles above this bound trigger a refit of the dynamic pick mesh.
const MAX_DYNAMIC_PICK_TRIANGLES: usize = 100_000;

/// Why a live-surface read produced no answer; `Ok(None)` from the same call
/// means no usable hit.
#[derive(Clone, Copy, Debug)]
pub(crate) enum SculptSurfaceQueryError {
    /// A pick or shadow lock is busy; retry on the next frame.
    Busy,
    /// A pick or shadow lock is poisoned; the read cannot recover.
    Unavailable,
}

impl<T> From<TryLockError<T>> for SculptSurfaceQueryError {
    fn from(error: TryLockError<T>) -> Self {
        match error {
            TryLockError::WouldBlock => Self::Busy,
            TryLockError::Poisoned(_) => Self::Unavailable,
        }
    }
}

/// Whether two samples carry the same brush and clip settings, compared exactly; the ray and hold flag are not compared.
#[allow(clippy::float_cmp)]
pub(crate) fn same_brush_and_clip(a: &BrushRayStep, b: &BrushRayStep) -> bool {
    a.mode == b.mode
        && a.tip == b.tip
        && a.radius_mm == b.radius_mm
        && a.strength == b.strength
        && a.axis == b.axis
        && a.preserve_skirt == b.preserve_skirt
        && a.near_mm == b.near_mm
        && a.far_mm == b.far_mm
        && a.clip_plane == b.clip_plane
}

/// Whether two samples coalesce: origins within 1e-3 mm and a direction dot product of at least 1 - 1e-6; zero directions do not match.
pub(crate) fn same_ray(a: &BrushRayStep, b: &BrushRayStep) -> bool {
    let a_origin = Vec3::from_array(a.origin);
    let b_origin = Vec3::from_array(b.origin);
    let a_direction = Vec3::from_array(a.direction).normalize_or_zero();
    let b_direction = Vec3::from_array(b.direction).normalize_or_zero();
    a_origin.distance_squared(b_origin) <= 1e-6 && a_direction.dot(b_direction) >= 1.0 - 1e-6
}

enum SculptCommand {
    RayStep {
        stroke_id: u64,
        step: BrushRayStep,
        /// First sample of the stroke; a queued later sample never replaces it.
        first: bool,
    },
    BreakPath {
        stroke_id: u64,
    },
    /// Warm the wall cache around a local-millimeter center, within a local-millimeter radius, up to `budget` brush-grid groups.
    PrimeWallRegion {
        center: DVec3,
        radius_mm: f64,
        budget: usize,
    },
    #[cfg(test)]
    Apply {
        stroke_id: u64,
        stroke: BrushStroke,
        mode: BrushMode,
        tip: SculptTip,
        axis: Option<[f32; 3]>,
        dose: DabDose,
    },
    Finish,
}

/// Display geometry the worker refreshes for pick queries.
struct SculptPickState {
    mesh: Arc<Mesh>,
    shadow: Arc<RwLock<Vec<Vertex>>>,
    dirty_triangles: Vec<usize>,
    indices: Vec<u32>,
}

/// State shared between the frame thread and the worker thread.
struct WorkerState {
    shadow: Arc<RwLock<Vec<Vertex>>>,
    pick: Arc<RwLock<SculptPickState>>,
    pending_touched: Mutex<Vec<usize>>,
    full_sync: AtomicBool,
    /// Ordered local topology publications; base counts chain.
    topology_deltas: Mutex<VecDeque<SculptTopologyDelta>>,
    completions: Mutex<VecDeque<SculptCompletion>>,
    /// Serializes publication and draining of geometry updates and completions.
    publish_boundary: Mutex<()>,
    /// Odd while the worker mutates the shared display geometry.
    geometry_revision: AtomicU64,
    geometry_dirty: AtomicBool,
    completion_wake: Condvar,
    stopping: AtomicBool,
    error: Arc<Mutex<Option<SculptFailure>>>,
    #[cfg(test)]
    panic_on_next_command: AtomicBool,
    #[cfg(test)]
    input_trace: Mutex<Vec<SculptWorkerInput>>,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SculptWorkerInput {
    Ray {
        mode: BrushMode,
        hold: bool,
        preserve_skirt: bool,
        elapsed_ms: f64,
    },
    BreakPath,
    Finish,
}

/// Wall-clock dose timing for dispatched dabs, in milliseconds.
#[derive(Default)]
struct DabDispatchClock {
    last_dispatch_started_at: Option<Instant>,
}

impl DabDispatchClock {
    /// Milliseconds since the previous dispatch, capped at the full-dose window;
    /// the first dispatch reports the full window.
    fn next_elapsed_ms(&mut self, now: Instant) -> f64 {
        let elapsed_ms = self
            .last_dispatch_started_at
            .map_or(occluview_sculpt::DWELL_FULL_DOSE_MS, |last| {
                now.saturating_duration_since(last).as_secs_f64() * 1000.0
            });
        self.last_dispatch_started_at = Some(now);
        elapsed_ms.min(occluview_sculpt::DWELL_FULL_DOSE_MS)
    }
}

type SculptOutputSnapshot = (
    VecDeque<SculptTopologyDelta>,
    VecDeque<SculptCompletion>,
    Option<SculptUpdate>,
);

/// Why the worker produced nothing trustworthy; the UI formats user-facing text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SculptFailure {
    WorkerPanicked { message: String },
    Spawn { detail: String },
    KernelPool { detail: String },
    MissingUndoBaseline,
    ShadowPoisoned,
    ShadowShapeMismatch,
    InvalidVertexIndex,
    WorkerStatePoisoned,
    VertexCountChanged,
    TopologyRebuild { detail: String },
}

fn record_failure(error: &Mutex<Option<SculptFailure>>, failure: SculptFailure) {
    let mut slot = match error.lock() {
        Ok(slot) => slot,
        Err(poisoned) => poisoned.into_inner(),
    };
    if slot.is_none() {
        *slot = Some(failure);
    }
}

impl WorkerState {
    fn begin_geometry_update(&self) {
        self.geometry_revision.fetch_add(1, Ordering::AcqRel);
    }

    fn finish_geometry_update(&self) {
        self.geometry_revision.fetch_add(1, Ordering::Release);
    }

    #[cfg(test)]
    fn record_input(&self, input: SculptWorkerInput) {
        if let Ok(mut trace) = self.input_trace.lock() {
            trace.push(input);
        }
    }

    fn reset_pick_geometry(&self, mesh: Arc<Mesh>, indices: Vec<u32>) {
        match self.pick.write() {
            Ok(mut pick) => {
                pick.mesh = mesh;
                pick.indices = indices;
                pick.dirty_triangles.clear();
            }
            Err(_) => self.set_error(SculptFailure::WorkerStatePoisoned),
        }
    }

    /// Validate and queue one local vertex and face patch for the next frame.
    fn record_topology(&self, delta: SculptTopologyDelta) {
        let Ok(_publish) = self.publish_boundary.lock() else {
            self.set_error(SculptFailure::WorkerStatePoisoned);
            return;
        };
        let Ok(mut pick) = self.pick.write() else {
            self.set_error(SculptFailure::WorkerStatePoisoned);
            return;
        };
        if pick.indices.len() != delta.base_index_count {
            self.set_error(SculptFailure::ShadowShapeMismatch);
            return;
        }
        pick.indices.resize(delta.live_index_count, 0);
        for update in &delta.face_updates {
            let start = update.triangle as usize * 3;
            let Some(row) = pick.indices.get_mut(start..start + 3) else {
                self.set_error(SculptFailure::ShadowShapeMismatch);
                return;
            };
            row.copy_from_slice(&update.indices);
        }
        let Ok(shadow) = pick.shadow.read() else {
            self.set_error(SculptFailure::ShadowPoisoned);
            return;
        };
        let shadow_len = shadow.len();
        drop(shadow);
        if pick
            .indices
            .iter()
            .any(|&index| index as usize >= shadow_len)
        {
            self.set_error(SculptFailure::InvalidVertexIndex);
            return;
        }
        pick.dirty_triangles
            .extend(delta.dirty_triangles.iter().copied());
        if let Err(failure) = self.refit_dirty_pick_mesh(&mut pick) {
            self.set_error(failure);
            return;
        }
        let Ok(mut topology_deltas) = self.topology_deltas.lock() else {
            self.set_error(SculptFailure::WorkerStatePoisoned);
            return;
        };
        topology_deltas.push_back(delta);
        self.geometry_dirty.store(true, Ordering::Release);
    }

    /// Queue touched vertex ids and dirty pick triangles; a touched overflow forces a full sync.
    fn record_touched(&self, touched: Vec<usize>, dirty_triangles: Vec<usize>) {
        let has_touched = !touched.is_empty();
        let Ok(_publish) = self.publish_boundary.lock() else {
            self.set_error(SculptFailure::WorkerStatePoisoned);
            return;
        };
        if !touched.is_empty() && !self.full_sync.load(Ordering::Acquire) {
            let Ok(mut pending) = self.pending_touched.lock() else {
                self.set_error(SculptFailure::WorkerStatePoisoned);
                return;
            };
            pending.extend(touched);
            if pending.len() > MAX_PENDING_TOUCHED_VERTICES {
                pending.clear();
                self.full_sync.store(true, Ordering::Release);
            }
        }
        if has_touched {
            self.geometry_dirty.store(true, Ordering::Release);
        }

        let Ok(mut pick) = self.pick.write() else {
            self.set_error(SculptFailure::WorkerStatePoisoned);
            return;
        };
        let Ok(shadow) = pick.shadow.read() else {
            self.set_error(SculptFailure::ShadowPoisoned);
            return;
        };
        let shadow_len = shadow.len();
        drop(shadow);
        if shadow_len < pick.mesh.vertices().len()
            || pick
                .indices
                .iter()
                .any(|&index| index as usize >= shadow_len)
        {
            self.set_error(SculptFailure::ShadowShapeMismatch);
            return;
        }
        pick.dirty_triangles.extend(dirty_triangles);
        if let Err(failure) = self.refit_dirty_pick_mesh(&mut pick) {
            self.set_error(failure);
            return;
        }
    }

    /// Sort the dirty pick triangles and refit the dynamic pick mesh past the bound.
    fn refit_dirty_pick_mesh(&self, pick: &mut SculptPickState) -> Result<(), SculptFailure> {
        pick.dirty_triangles.sort_unstable();
        pick.dirty_triangles.dedup();
        if pick.dirty_triangles.len() <= MAX_DYNAMIC_PICK_TRIANGLES {
            return Ok(());
        }
        let shadow = pick
            .shadow
            .read()
            .map_err(|_| SculptFailure::ShadowPoisoned)?
            .clone();
        let mesh = pick
            .mesh
            .with_sculpted_geometry(shadow, pick.indices.clone())
            .ok_or(SculptFailure::ShadowShapeMismatch)?;
        mesh.warm_bvh();
        pick.mesh = Arc::new(mesh);
        pick.dirty_triangles.clear();
        Ok(())
    }

    /// Block while the completion buffer is full; `false` when stopping or a lock is poisoned.
    fn push_completion(&self, completion: SculptCompletion) -> bool {
        let Ok(mut completions) = self.completions.lock() else {
            self.set_error(SculptFailure::WorkerStatePoisoned);
            return false;
        };
        while completions.len() >= MAX_PENDING_COMPLETIONS && !self.stopping.load(Ordering::Acquire)
        {
            completions = if let Ok(completions) = self.completion_wake.wait(completions) {
                completions
            } else {
                self.set_error(SculptFailure::WorkerStatePoisoned);
                return false;
            };
        }
        if self.stopping.load(Ordering::Acquire) {
            return false;
        }
        // Release the completion lock before taking the publish boundary, or a
        // backlog can deadlock.
        drop(completions);
        let Ok(_publish) = self.publish_boundary.lock() else {
            self.set_error(SculptFailure::WorkerStatePoisoned);
            return false;
        };
        let Ok(mut completions) = self.completions.lock() else {
            self.set_error(SculptFailure::WorkerStatePoisoned);
            return false;
        };
        if self.stopping.load(Ordering::Acquire) || completions.len() >= MAX_PENDING_COMPLETIONS {
            return false;
        }
        completions.push_back(completion);
        #[cfg(test)]
        self.completion_wake.notify_all();
        true
    }

    fn set_error(&self, failure: SculptFailure) {
        record_failure(&self.error, failure);
    }

    fn has_error(&self) -> bool {
        match self.error.lock() {
            Ok(error) => error.is_some(),
            Err(poisoned) => poisoned.into_inner().is_some(),
        }
    }

    /// Re-queue a drained update the frame path could not apply; never blocks,
    /// and a busy publication or backlog lock marks the next drain as a full sync.
    fn restore_update(&self, update: SculptUpdate) {
        let _publish = match self.publish_boundary.try_lock() {
            Ok(publish) => publish,
            Err(TryLockError::WouldBlock) => {
                self.full_sync.store(true, Ordering::Release);
                return;
            }
            Err(TryLockError::Poisoned(_)) => {
                self.set_error(SculptFailure::WorkerStatePoisoned);
                return;
            }
        };
        if update.full_sync {
            self.full_sync.store(true, Ordering::Release);
            return;
        }
        if update.touched.is_empty() {
            return;
        }
        let mut pending = match self.pending_touched.try_lock() {
            Ok(pending) => pending,
            Err(TryLockError::WouldBlock) => {
                self.full_sync.store(true, Ordering::Release);
                return;
            }
            Err(TryLockError::Poisoned(_)) => {
                self.set_error(SculptFailure::WorkerStatePoisoned);
                return;
            }
        };
        pending.extend(update.touched);
        if pending.len() > MAX_PENDING_TOUCHED_VERTICES {
            pending.clear();
            self.full_sync.store(true, Ordering::Release);
        }
    }

    /// Mark the next drain authoritative.
    fn request_full_sync(&self) {
        self.full_sync.store(true, Ordering::Release);
    }

    /// Non-blocking output lock; a poisoned lock latches `WorkerStatePoisoned`.
    fn try_lock_output<'a, T>(
        &self,
        slot: &'a Mutex<T>,
    ) -> Result<std::sync::MutexGuard<'a, T>, ()> {
        match slot.try_lock() {
            Ok(guard) => Ok(guard),
            Err(TryLockError::WouldBlock) => Err(()),
            Err(TryLockError::Poisoned(_)) => {
                self.set_error(SculptFailure::WorkerStatePoisoned);
                Err(())
            }
        }
    }

    /// Non-blocking drain of all output queues; `Err` when a lock is busy or poisoned (poison latches `WorkerStatePoisoned`).
    fn take_ordered_outputs(&self) -> Result<SculptOutputSnapshot, ()> {
        let _publish = self.try_lock_output(&self.publish_boundary)?;
        let mut topology_deltas = self.try_lock_output(&self.topology_deltas)?;
        let mut completions = self.try_lock_output(&self.completions)?;
        let mut pending = self.try_lock_output(&self.pending_touched)?;
        let topology_deltas = std::mem::take(&mut *topology_deltas);
        let completions = std::mem::take(&mut *completions);
        let full_sync = self.full_sync.swap(false, Ordering::AcqRel);
        let touched = std::mem::take(&mut *pending);
        self.completion_wake.notify_all();
        let update =
            (full_sync || !touched.is_empty()).then_some(SculptUpdate { touched, full_sync });
        Ok((topology_deltas, completions, update))
    }
}

/// A completed stroke that is ready to become one undoable scene edit.
pub(crate) struct SculptCompletion {
    pub(crate) before: Arc<Mesh>,
    pub(crate) mesh: Arc<Mesh>,
    /// Display revision after this stroke's commit; the uncommitted flag clears only while it is current.
    pub(crate) geometry_revision: u64,
}

/// Sparse live update accumulated by the worker between UI frames.
pub(crate) struct SculptUpdate {
    /// Vertex ids to re-upload; unsorted and not deduplicated.
    pub(crate) touched: Vec<usize>,
    /// Re-read and upload the whole live geometry instead of `touched`.
    pub(crate) full_sync: bool,
}

/// Persistent worker for one prepared layer.
pub(crate) struct SculptWorker {
    pub(crate) layer_id: SceneMeshId,
    /// Identity of the committed geometry this worker is authoritative for.
    pub(crate) topology_id: u64,
    /// Prepared topology of the committed mesh; the frame path uploads it with
    /// live geometry and replaces it after a commit.
    pub(crate) topology: PreparedSceneTopology,
    /// Layer transform inverse captured at prepare; a queued press must match it.
    pub(crate) world_to_local: Affine3A,
    /// Mesh-local millimeters per world millimeter.
    pub(crate) local_per_world: f32,
    state: Arc<WorkerState>,
    queue: Arc<SculptCommandQueue>,
    /// Avoid sending repeated hover-prime commands for the same local patch.
    last_wall_prime: Mutex<Option<(DVec3, f64)>>,
    worker_thread: Option<JoinHandle<()>>,
}

impl SculptWorker {
    /// Start the kernel pool and worker thread for `session`; a pool or thread
    /// spawn failure is latched for `take_error` and leaves the returned worker
    /// without a thread.
    pub(crate) fn spawn(session: SculptSession) -> Self {
        let layer_id = session.layer_id;
        let topology_id = session.topology_id;
        let topology = session.topology;
        let world_to_local = session.world_to_local;
        let local_per_world = session.local_per_world;
        let indices = session.session.indices().to_vec();
        let error = Arc::new(Mutex::new(None));
        let state = Arc::new(WorkerState {
            shadow: Arc::clone(&session.shadow),
            pick: Arc::new(RwLock::new(SculptPickState {
                mesh: Arc::clone(&session.base_mesh),
                shadow: Arc::clone(&session.shadow),
                dirty_triangles: Vec::new(),
                indices,
            })),
            pending_touched: Mutex::new(Vec::new()),
            full_sync: AtomicBool::new(false),
            topology_deltas: Mutex::new(VecDeque::new()),
            completions: Mutex::new(VecDeque::new()),
            publish_boundary: Mutex::new(()),
            geometry_revision: AtomicU64::new(0),
            geometry_dirty: AtomicBool::new(false),
            completion_wake: Condvar::new(),
            stopping: AtomicBool::new(false),
            error: Arc::clone(&error),
            #[cfg(test)]
            panic_on_next_command: AtomicBool::new(false),
            #[cfg(test)]
            input_trace: Mutex::new(Vec::new()),
        });
        let queue = Arc::new(SculptCommandQueue::with_error(error));
        let worker_queue = Arc::clone(&queue);
        let worker_state = Arc::clone(&state);
        let pool_threads = thread::available_parallelism()
            .map_or(1, |count| count.get().saturating_sub(1).clamp(1, 4));
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(pool_threads)
            .thread_name(|index| format!("occluview-sculpt-kernel-{index}"))
            .build();
        let worker_thread = match pool {
            Ok(pool) => {
                let spawn_result = thread::Builder::new()
                    .name("occluview-sculpt-worker".to_string())
                    .spawn(move || {
                        // Unwind builds turn a worker panic into a typed failure, not a crash.
                        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            run_worker(session, worker_queue.clone(), worker_state.clone(), pool);
                        }));
                        if let Err(payload) = result {
                            worker_state.set_error(SculptFailure::WorkerPanicked {
                                message: panic_message(payload),
                            });
                            worker_queue.mark_idle();
                        }
                    });
                match spawn_result {
                    Ok(handle) => Some(handle),
                    Err(error) => {
                        state.set_error(SculptFailure::Spawn {
                            detail: error.to_string(),
                        });
                        None
                    }
                }
            }
            Err(error) => {
                state.set_error(SculptFailure::KernelPool {
                    detail: error.to_string(),
                });
                None
            }
        };
        Self {
            layer_id,
            topology_id,
            topology,
            world_to_local,
            local_per_world,
            state,
            queue,
            last_wall_prime: Mutex::new(None),
            worker_thread,
        }
    }

    /// Submit one transformed viewport ray sample; `false` leaves it unconsumed.
    pub(crate) fn try_apply_ray_step(&self, step: BrushRayStep) -> bool {
        let accepted = self.queue.push_ray_step(step);
        if accepted {
            if let Ok(mut last_prime) = self.last_wall_prime.lock() {
                *last_prime = None;
            }
        }
        accepted
    }

    /// Queue a break in the swept pointer path; `false` only when the queue is full or shut down.
    pub(crate) fn try_break_ray_path(&self) -> bool {
        self.queue.push_break_path()
    }

    /// Warm a bounded opposite-wall cache from the idle hover cursor; a repeat within
    /// half the radius and ten percent of the radius returns `true` without queuing,
    /// and invalid arguments, an open stroke, a busy worker or a full queue return `false`.
    pub(crate) fn try_prime_wall_region(
        &self,
        center: DVec3,
        radius_mm: f64,
        budget: usize,
    ) -> bool {
        if !center.is_finite() || !radius_mm.is_finite() || radius_mm <= 0.0 || budget == 0 {
            return false;
        }
        if !self.is_quiescent() {
            return false;
        }
        let Ok(mut last_prime) = self.last_wall_prime.lock() else {
            return false;
        };
        if last_prime.is_some_and(|(previous, previous_radius)| {
            previous.distance_squared(center) <= (radius_mm * 0.5).powi(2)
                && (previous_radius - radius_mm).abs() <= radius_mm * 0.1
        }) {
            return true;
        }
        let accepted = self.queue.push_prime_wall_region(center, radius_mm, budget);
        if accepted {
            *last_prime = Some((center, radius_mm));
        }
        accepted
    }

    /// Queue the commit of the open stroke; `true` when no stroke is open,
    /// `false` when the queue is full or shut down.
    pub(crate) fn finish_stroke(&self) -> bool {
        self.queue.push_finish()
    }

    pub(crate) fn shadow(&self) -> Arc<RwLock<Vec<Vertex>>> {
        Arc::clone(&self.state.shadow)
    }

    pub(crate) fn has_uncommitted_geometry(&self) -> bool {
        self.state.geometry_dirty.load(Ordering::Acquire)
    }

    /// Clear the uncommitted flag when `geometry_revision` is still the newest;
    /// a busy or poisoned publication lock leaves it set.
    pub(crate) fn mark_geometry_committed(&self, geometry_revision: u64) {
        let Ok(_publish) = self.state.publish_boundary.try_lock() else {
            return;
        };
        // The lock keeps an older completion's clear from racing a later stroke.
        if self.state.geometry_revision.load(Ordering::Acquire) == geometry_revision {
            self.state.geometry_dirty.store(false, Ordering::Release);
        }
    }

    /// Copy the latest display arrays; `None` while a worker mutation is in flight,
    /// starts during the copy, or a lock is poisoned.
    pub(crate) fn live_geometry(&self) -> Option<(Vec<Vertex>, Vec<u32>)> {
        let before = self.state.geometry_revision.load(Ordering::Acquire);
        if !before.is_multiple_of(2) {
            return None;
        }
        let pick = self.state.pick.try_read().ok()?;
        let shadow = pick.shadow.try_read().ok()?;
        let vertices = shadow.clone();
        let indices = pick.indices.clone();
        drop(shadow);
        drop(pick);
        let after = self.state.geometry_revision.load(Ordering::Acquire);
        (before == after).then_some((vertices, indices))
    }

    /// Read the hit and interpolated normal; `Ok(None)` when no triangle is hit,
    /// `Busy` while a worker mutation holds the lock, `Unavailable` when it is poisoned.
    pub(crate) fn pick_local_surface(
        &self,
        origin: Vec3,
        direction: Vec3,
        keep: impl Fn(Vec3) -> bool,
    ) -> Result<Option<(usize, Vec3, Vec3)>, SculptSurfaceQueryError> {
        let pick = self
            .state
            .pick
            .try_read()
            .map_err(SculptSurfaceQueryError::from)?;
        let shadow = pick
            .shadow
            .try_read()
            .map_err(SculptSurfaceQueryError::from)?;
        let Some((triangle, point)) = pick.mesh.pick_ray_local_with_vertices(
            occluview_core::LiveRayPick::new(&shadow, &pick.dirty_triangles, origin, direction)
                .with_indices(&pick.indices),
            keep,
        ) else {
            return Ok(None);
        };
        let Some(corners) = pick
            .indices
            .get(triangle.saturating_mul(3)..triangle.saturating_mul(3).saturating_add(3))
        else {
            return Ok(None);
        };
        let (Some(a), Some(b), Some(c)) = (
            shadow.get(corners[0] as usize),
            shadow.get(corners[1] as usize),
            shadow.get(corners[2] as usize),
        ) else {
            return Ok(None);
        };
        let pa = Vec3::from_array(a.position);
        let ab = Vec3::from_array(b.position) - pa;
        let ac = Vec3::from_array(c.position) - pa;
        let offset = point - pa;
        let denominator = ab.cross(ac).length_squared();
        let mut normal = ab.cross(ac).normalize_or_zero();
        if denominator.is_finite() && denominator > 0.0 {
            let v =
                (ac.length_squared() * offset.dot(ab) - ab.dot(ac) * offset.dot(ac)) / denominator;
            let w =
                (ab.length_squared() * offset.dot(ac) - ab.dot(ac) * offset.dot(ab)) / denominator;
            let smooth = Vec3::from_array(a.normal) * (1.0 - v - w)
                + Vec3::from_array(b.normal) * v
                + Vec3::from_array(c.normal) * w;
            if smooth.is_finite() && smooth.length_squared() > f32::EPSILON {
                normal = smooth.normalize();
            }
        }
        Ok(Some((triangle, point, normal)))
    }

    /// Take the latched failure; `None` when none is latched or the error lock is
    /// busy, so the caller retries on a later frame.
    pub(crate) fn take_error(&self) -> Option<SculptFailure> {
        match self.state.error.try_lock() {
            Ok(mut error) => error.take(),
            Err(TryLockError::WouldBlock) => None,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner().take(),
        }
    }

    pub(crate) fn restore_update(&self, update: SculptUpdate) {
        self.state.restore_update(update);
    }

    pub(crate) fn request_full_sync(&self) {
        self.state.request_full_sync();
    }

    /// Drain all output queues under one publication boundary.
    pub(crate) fn take_ordered_outputs(&self) -> Result<SculptOutputSnapshot, ()> {
        self.state.take_ordered_outputs()
    }

    /// Whether no command or output is pending; a contended lock reports
    /// non-quiescent so Done and undo wait for the next frame.
    pub(crate) fn is_quiescent(&self) -> bool {
        let Ok(_publish) = self.state.publish_boundary.try_lock() else {
            return false;
        };
        self.queue.is_idle()
            && self
                .state
                .completions
                .try_lock()
                .is_ok_and(|completions| completions.is_empty())
            && self
                .state
                .pending_touched
                .try_lock()
                .is_ok_and(|touched| touched.is_empty())
            && !self.state.full_sync.load(Ordering::Acquire)
            && self
                .state
                .topology_deltas
                .try_lock()
                .is_ok_and(|deltas| deltas.is_empty())
    }
}

impl Drop for SculptWorker {
    fn drop(&mut self) {
        self.state.stopping.store(true, Ordering::Release);
        self.state.completion_wake.notify_all();
        self.queue.shutdown();
        let Some(worker_thread) = self.worker_thread.take() else {
            return;
        };
        // Defensive: never self-join if drop runs on the worker thread.
        if worker_thread.thread().id() != thread::current().id() {
            let _ = worker_thread.join();
        }
    }
}

#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;
