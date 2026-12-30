//! Bounded command queue and background worker for interactive sculpting.
//! The frame thread submits commands and drains outputs; the kernel never runs on it.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock, TryLockError};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use glam::{Affine3A, DVec3, Vec3};

use occluview_core::{Mesh, SceneMeshId, Vertex};
use occluview_render::PreparedSceneTopology;

use crate::sculpt::kernel::BrushRayStep;
use crate::sculpt::tool::SculptSession;

mod queue;

mod run;

/// Squared-distance and direction tolerance for coalescing ray samples.
const RAY_COALESCE_EPSILON: f32 = 1e-6;

/// Milliseconds per second for dwell timing.
const MILLIS_PER_SECOND: f64 = 1000.0;

/// Maximum worker threads allocated to the sculpt kernel pool.
const MAX_KERNEL_POOL_THREADS: usize = 4;

/// Relative radius tolerance for skipping a repeated prime-wall request.
const PRIME_WALL_RADIUS_TOLERANCE_RATIO: f64 = 0.1;

/// Number of vertex indices in one triangle.
const TRIANGLE_VERTICES: usize = 3;

mod state;

use queue::SculptCommandQueue;
use run::{panic_message, run_worker};
pub use state::SculptOutputSnapshot;
use state::{SculptPickState, WorkerState};

#[cfg(any(test, feature = "test-support"))]
mod test_support;

const MAX_RAY_STEPS_PER_STROKE: usize = 4;

const MAX_QUEUED_COMMANDS: usize = 64;

const MAX_PENDING_COMPLETIONS: usize = 2;

const MAX_PENDING_TOUCHED_VERTICES: usize = 250_000;

#[cfg(test)]
const MAX_DYNAMIC_PICK_TRIANGLES: usize = 100_000;

/// Why a live-surface read produced no answer; `Ok(None)` means no usable hit.
#[derive(Clone, Copy, Debug)]
pub enum SculptSurfaceQueryError {
    /// A lock is held; retry on the next frame.
    Busy,
    /// A lock is poisoned.
    Unavailable,
}

/// Why an ordered output drain produced no snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SculptOutputError {
    /// One of the output locks is held; retry on the next frame.
    Busy,
    /// One of the output locks is poisoned.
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

#[expect(
    clippy::float_cmp,
    reason = "Brush samples are compared for exact field equality."
)]
fn same_brush_and_clip(a: &BrushRayStep, b: &BrushRayStep) -> bool {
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

fn same_ray(a: &BrushRayStep, b: &BrushRayStep) -> bool {
    let a_origin = Vec3::from_array(a.origin);
    let b_origin = Vec3::from_array(b.origin);
    let a_direction = Vec3::from_array(a.direction).normalize_or_zero();
    let b_direction = Vec3::from_array(b.direction).normalize_or_zero();
    a_origin.distance_squared(b_origin) <= RAY_COALESCE_EPSILON
        && a_direction.dot(b_direction) >= 1.0 - RAY_COALESCE_EPSILON
}

pub(in crate::sculpt) fn ray_samples_coalesce(
    previous: &BrushRayStep,
    next: &BrushRayStep,
) -> bool {
    let both_travel = !previous.hold && !next.hold;
    let same_held_ray = previous.hold && next.hold && same_ray(previous, next);
    same_brush_and_clip(previous, next) && (both_travel || same_held_ray)
}

enum SculptCommand {
    RayStep {
        stroke_id: u64,
        step: BrushRayStep,
        first: bool,
    },
    BreakPath {
        stroke_id: u64,
    },
    PrimeWallRegion {
        center: DVec3,
        radius_mm: f64,
        budget: usize,
    },
    Finish,
}

#[derive(Default)]
struct DabDispatchClock {
    last_dispatch_started_at: Option<Instant>,
}

impl DabDispatchClock {
    /// Milliseconds since the previous dispatch, capped at the full-dose window; the first
    /// reports the full window.
    fn next_elapsed_ms(&mut self, now: Instant) -> f64 {
        let elapsed_ms = self
            .last_dispatch_started_at
            .map_or(occluview_sculpt::DWELL_FULL_DOSE_MS, |last| {
                now.saturating_duration_since(last).as_secs_f64() * MILLIS_PER_SECOND
            });
        self.last_dispatch_started_at = Some(now);
        elapsed_ms.min(occluview_sculpt::DWELL_FULL_DOSE_MS)
    }
}

/// Why a sculpt worker or stroke failed.
#[derive(Clone, Debug, PartialEq)]
pub enum SculptFailure {
    /// The worker thread panicked.
    WorkerPanicked {
        /// Panic message if one was captured.
        message: String,
    },
    /// The worker thread could not be spawned.
    Spawn {
        /// Operating system error text.
        detail: String,
    },
    /// The kernel thread pool could not be built.
    KernelPool {
        /// Thread pool error text.
        detail: String,
    },
    /// No pre-stroke mesh baseline was captured.
    MissingUndoBaseline,
    /// The shadow lock is poisoned.
    ShadowPoisoned,
    /// Shadow and live vertex counts disagree.
    ShadowShapeMismatch,
    /// A touched vertex id is out of range.
    InvalidVertexIndex,
    /// A worker state lock is poisoned.
    WorkerStatePoisoned,
    /// The vertex count changed in a way the commit cannot accept.
    VertexCountChanged,
    /// Rebuilding the topology after a stroke failed.
    TopologyRebuild {
        /// Error message from the rebuild.
        detail: String,
    },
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

/// A completed stroke that is ready to become one undoable scene edit.
pub struct SculptCompletion {
    /// Mesh before the stroke; the undo target.
    pub before: Arc<Mesh>,
    /// Mesh after the stroke.
    pub mesh: Arc<Mesh>,
    /// Content revision of this stroke's commit; the uncommitted flag clears only while current.
    pub geometry_revision: u64,
}

/// Display update applying a committed state back to the scene.
pub struct SculptUpdate {
    /// Vertex ids changed by the update.
    pub touched: Vec<usize>,
    /// Whether every vertex and triangle must be resent.
    pub full_sync: bool,
}

/// Persistent worker for one prepared layer.
pub struct SculptWorker {
    /// Layer served by this worker.
    pub layer_id: SceneMeshId,
    /// Topology identity of the prepared layer.
    pub topology_id: u64,
    /// Prepared topology of the committed mesh; uploaded with live geometry and replaced
    /// after a commit.
    pub topology: PreparedSceneTopology,
    /// Layer transform inverse captured at prepare; a queued press must match it.
    pub world_to_local: Affine3A,
    /// Mesh-local millimeters per world millimeter.
    pub local_per_world: f32,
    state: Arc<WorkerState>,
    queue: Arc<SculptCommandQueue>,
    last_wall_prime: Mutex<Option<(DVec3, f64)>>,
    worker_thread: Option<JoinHandle<()>>,
}

impl SculptWorker {
    /// Start the kernel pool and worker thread for `session`; a spawn failure is latched
    /// for `take_error`.
    pub fn spawn(session: SculptSession) -> Self {
        let layer_id = session.layer_id;
        let topology_id = session.topology_id;
        let topology = session.topology;
        let world_to_local = session.world_to_local;
        let local_per_world = session.local_per_world;
        let error = Arc::new(Mutex::new(None));
        let state = Arc::new(build_worker_state(&session, Arc::clone(&error)));
        let queue = Arc::new(SculptCommandQueue::with_error(error));
        let worker_thread = spawn_worker_thread(session, &queue, &state);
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
    pub fn try_apply_ray_step(&self, step: BrushRayStep) -> bool {
        let accepted = self.queue.push_ray_step(step);
        if accepted && let Ok(mut last_prime) = self.last_wall_prime.lock() {
            *last_prime = None;
        }
        accepted
    }

    /// Queue a break in the swept pointer path; `true` when queued, already last, or no
    /// stroke is open.
    pub fn try_break_ray_path(&self) -> bool {
        self.queue.push_break_path()
    }

    /// Warm a bounded opposite-wall cache; `false` on bad arguments, open stroke, busy
    /// worker or full queue, `true` on a nearby repeat without queuing.
    pub fn try_prime_wall_region(&self, center: DVec3, radius_mm: f64, budget: usize) -> bool {
        if !center.is_finite() || !radius_mm.is_finite() || radius_mm <= 0.0 || budget == 0 {
            return false;
        }
        if !self.is_quiescent() {
            return false;
        }
        if self.queue.has_open_stroke() {
            return false;
        }
        let Ok(mut last_prime) = self.last_wall_prime.lock() else {
            return false;
        };
        if last_prime.is_some_and(|(previous, previous_radius)| {
            previous.distance_squared(center) <= (radius_mm * 0.5).powi(2)
                && (previous_radius - radius_mm).abs()
                    <= radius_mm * PRIME_WALL_RADIUS_TOLERANCE_RATIO
        }) {
            return true;
        }
        let accepted = self.queue.push_prime_wall_region(center, radius_mm, budget);
        if accepted {
            *last_prime = Some((center, radius_mm));
        }
        accepted
    }

    /// Queue a finish command for the current stroke; `false` when the queue rejects it.
    pub fn finish_stroke(&self) -> bool {
        self.queue.push_finish()
    }

    /// Shared display shadow of the layer's vertices.
    pub fn shadow(&self) -> Arc<RwLock<Vec<Vertex>>> {
        Arc::clone(&self.state.shadow)
    }

    /// Whether a completed stroke has not been marked committed yet.
    pub fn has_uncommitted_geometry(&self) -> bool {
        self.state.geometry_dirty.load(Ordering::Acquire)
    }

    /// Clear the uncommitted flag when `geometry_revision` is still newest; a busy or
    /// poisoned lock leaves it set.
    pub fn mark_geometry_committed(&self, geometry_revision: u64) {
        let Ok(_publish) = self.state.publish_boundary.try_lock() else {
            return;
        };
        // The lock keeps an older completion's clear from racing a later stroke.
        if self.state.content_revision.load(Ordering::Acquire) == geometry_revision {
            self.state.geometry_dirty.store(false, Ordering::Release);
        }
    }

    /// Copy the latest display arrays; `None` while a mutation or copy is in flight or a
    /// lock is poisoned.
    pub fn live_geometry(&self) -> Option<(Vec<Vertex>, Vec<u32>)> {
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

    /// Read the hit triangle, point and normal; `Busy` while a lock is held, `Unavailable`
    /// when poisoned.
    ///
    /// # Errors
    ///
    /// Returns [`SculptSurfaceQueryError::Busy`] when the pick or shadow lock is held,
    /// or [`SculptSurfaceQueryError::Unavailable`] when one of them is poisoned.
    #[expect(
        clippy::many_single_char_names,
        reason = "a, b, c are the three triangle corners and v, w are barycentric weights"
    )]
    pub fn pick_local_surface(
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
        let Some((triangle, point)) = pick.tree.as_ref().and_then(|tree| {
            tree.pick(
                &shadow,
                &pick.indices,
                &pick.dirty_triangles,
                origin,
                direction,
                keep,
            )
        }) else {
            return Ok(None);
        };
        let Some(corners) = pick.indices.get(
            triangle.saturating_mul(TRIANGLE_VERTICES)
                ..triangle
                    .saturating_mul(TRIANGLE_VERTICES)
                    .saturating_add(TRIANGLE_VERTICES),
        ) else {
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

    /// Take the latched failure; `None` when none is latched or the error lock is busy.
    pub fn take_error(&self) -> Option<SculptFailure> {
        match self.state.error.try_lock() {
            Ok(mut error) => error.take(),
            Err(TryLockError::WouldBlock) => None,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner().take(),
        }
    }

    /// Apply a display update that restores already committed geometry.
    pub fn restore_update(&self, update: SculptUpdate) {
        self.state.restore_update(update);
    }

    /// Ask the next drain to resend every vertex and triangle.
    pub fn request_full_sync(&self) {
        self.state.request_full_sync();
    }

    /// Drain topology deltas, completions and the pending update in that order.
    ///
    /// # Errors
    ///
    /// Returns [`SculptOutputError::Busy`] when an output lock is held, or
    /// [`SculptOutputError::Unavailable`] when a lock is poisoned; a poisoned lock
    /// also latches [`SculptFailure::WorkerStatePoisoned`].
    pub fn take_ordered_outputs(&self) -> Result<SculptOutputSnapshot, SculptOutputError> {
        self.state.take_ordered_outputs()
    }

    /// Whether the queue and all output buffers are empty and no locks are held.
    pub fn is_quiescent(&self) -> bool {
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

fn build_worker_state(
    session: &SculptSession,
    error: Arc<Mutex<Option<SculptFailure>>>,
) -> WorkerState {
    let indices = session.session.indices().to_vec();
    WorkerState {
        shadow: Arc::clone(&session.shadow),
        pick: Arc::new(RwLock::new(SculptPickState {
            mesh: Arc::clone(&session.base_mesh),
            shadow: Arc::clone(&session.shadow),
            tree: occluview_core::LivePickTree::new(&session.base_mesh),
            dirty_triangles: Vec::new(),
            indices,
        })),
        pending_touched: Mutex::new(Vec::new()),
        full_sync: AtomicBool::new(false),
        topology_deltas: Mutex::new(VecDeque::new()),
        completions: Mutex::new(VecDeque::new()),
        publish_boundary: Mutex::new(()),
        geometry_revision: AtomicU64::new(0),
        content_revision: AtomicU64::new(0),
        geometry_dirty: AtomicBool::new(false),
        completion_wake: Condvar::new(),
        stopping: AtomicBool::new(false),
        failed: AtomicBool::new(false),
        error,
    }
}

fn record_worker_panic(
    payload: Box<dyn std::any::Any + Send>,
    state: &WorkerState,
    queue: &SculptCommandQueue,
) {
    state.set_error(SculptFailure::WorkerPanicked {
        message: panic_message(payload),
    });
    queue.mark_idle();
}

fn spawn_worker_thread(
    session: SculptSession,
    queue: &Arc<SculptCommandQueue>,
    state: &Arc<WorkerState>,
) -> Option<JoinHandle<()>> {
    let worker_queue = Arc::clone(queue);
    let worker_state = Arc::clone(state);
    let pool_threads = thread::available_parallelism().map_or(1, |count| {
        count
            .get()
            .saturating_sub(1)
            .clamp(1, MAX_KERNEL_POOL_THREADS)
    });
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(pool_threads)
        .thread_name(|index| format!("occluview-sculpt-kernel-{index}"))
        .build();
    let spawn_result = match pool {
        Ok(pool) => thread::Builder::new()
            .name("occluview-sculpt-worker".to_string())
            .spawn(move || {
                // Unwind builds turn a worker panic into a typed failure, not a crash.
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run_worker(session, worker_queue.clone(), worker_state.clone(), pool);
                }));
                if let Err(payload) = result {
                    record_worker_panic(payload, &worker_state, &worker_queue);
                }
            }),
        Err(error) => {
            state.set_error(SculptFailure::KernelPool {
                detail: error.to_string(),
            });
            return None;
        }
    };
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
            // Worker results arrive through shared state; join only reaps the thread.
            drop(worker_thread.join());
        }
    }
}

#[cfg(test)]
mod tests;
