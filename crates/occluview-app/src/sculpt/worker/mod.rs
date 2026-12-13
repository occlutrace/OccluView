//! Bounded command queue and background worker for interactive sculpting.
//!
//! The viewport must never wait for a mesh kernel.
//!
//! The frame thread submits brush commands and drains topology deltas, sparse
//! updates and completions; the kernel never runs on the frame thread.

use crate::sculpt::sculpt_kernel::BrushRayStep;
#[cfg(test)]
use crate::sculpt::sculpt_kernel::{BrushMode, BrushStroke, DabDose};
#[cfg(test)]
use crate::sculpt::sculpt_tool::SculptTip;
use crate::sculpt::sculpt_tool::{DabFailure, DabOutcome, SculptPickState, SculptSession};
use glam::{Affine3A, DVec3, Vec3};
use occluview_core::{Mesh, SceneMeshId, Vertex};
use occluview_render::{PreparedSceneTopology, SculptTopologyDelta};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock, TryLockError};
use std::thread::{self, JoinHandle};
#[cfg(test)]
use std::time::Duration;
use std::time::Instant;

#[path = "worker_loop.rs"]
mod worker_loop;
use worker_loop::{panic_message, run_worker};

mod queue;
use queue::SculptCommandQueue;

/// Queued samples per stroke before new samples are rejected.
const MAX_RAY_STEPS_PER_STROKE: usize = 4;
/// Bound on queued commands. The last slot is reserved for Finish so a stroke
/// boundary is always admissible.
const MAX_QUEUED_COMMANDS: usize = 64;
/// Completions buffered between frames. A smaller bound slows the worker, so a
/// slow frame rate cannot grow an unbounded completion backlog.
const MAX_PENDING_COMPLETIONS: usize = 2;
/// Vertex ids buffered between frames. Above this bound the worker clears the
/// buffer and escalates to a full sync.
const MAX_PENDING_TOUCHED_VERTICES: usize = 250_000;
/// Dirty pick triangles above this bound trigger a refit of the dynamic pick mesh.
const MAX_DYNAMIC_PICK_TRIANGLES: usize = 100_000;

/// Whether a non-blocking surface read should retain or clear display state.
#[derive(Clone, Copy, Debug)]
pub(crate) enum SculptSurfaceQueryError {
    Busy,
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

// Queue coalescing must preserve exact captured brush settings; an epsilon
// could change the operation or its user-selected strength.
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

// Stationary rays coalesce when origin distance² <= 1e-6 mm² and the
// unit-direction dot product >= 1 - 1e-6; brush parameters use exact equality above.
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
        /// The first pointer sample is retained when later samples arrive
        /// before the worker starts it, so a quick press still has a dab.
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

struct WorkerState {
    shadow: Arc<RwLock<Vec<Vertex>>>,
    pick: Arc<RwLock<SculptPickState>>,
    pending_touched: Mutex<Vec<usize>>,
    full_sync: AtomicBool,
    /// Ordered local topology publications; each delta's base counts match
    /// the preceding publication.
    topology_deltas: Mutex<VecDeque<SculptTopologyDelta>>,
    completions: Mutex<VecDeque<SculptCompletion>>,
    /// Serializes publication and batch-draining of geometry updates and
    /// completions.
    publish_boundary: Mutex<()>,
    /// Odd while the worker mutates the shared display geometry.
    geometry_revision: AtomicU64,
    /// The scene still needs to be reconciled with live sculpt output.
    geometry_dirty: AtomicBool,
    completion_wake: Condvar,
    stopping: AtomicBool,
    error: Arc<Mutex<Option<SculptFailure>>>,
    /// Test-only: panic on the next command to exercise `spawn`'s panic guard.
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

/// Wall-clock dose timing for dispatched dabs, in milliseconds. One clock lives
/// for the whole worker session and is not reset by Finish or path breaks.
#[derive(Default)]
pub(crate) struct DabDispatchClock {
    last_dispatch_started_at: Option<Instant>,
}

impl DabDispatchClock {
    pub(crate) fn next_elapsed_ms(&mut self, now: Instant) -> f64 {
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

/// Why the worker produced nothing trustworthy. Carries domain detail only;
/// the UI formats user-facing text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SculptFailure {
    /// The background thread panicked; carries the payload text for diagnostics.
    WorkerPanicked { message: String },
    /// The worker thread could not be spawned.
    Spawn { detail: String },
    /// The sculpt kernel pool could not be created.
    KernelPool { detail: String },
    /// A finished stroke had no undo baseline.
    MissingUndoBaseline,
    /// The shadow vertex lock was poisoned.
    ShadowPoisoned,
    /// The display shadow does not match the shape of the kernel mesh.
    ShadowShapeMismatch,
    /// The kernel returned an id outside its prepared vertex array.
    InvalidVertexIndex,
    /// A worker-owned coordination lock was poisoned.
    WorkerStatePoisoned,
    /// The sculpt result changed the vertex count.
    VertexCountChanged,
    /// The final sculpted topology could not be built as a mesh.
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

    /// Publish one local vertex and face patch to the UI thread.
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
        pick.dirty_triangles.sort_unstable();
        pick.dirty_triangles.dedup();
        if pick.dirty_triangles.len() > MAX_DYNAMIC_PICK_TRIANGLES {
            let shadow = if let Ok(shadow) = pick.shadow.read() {
                shadow.clone()
            } else {
                self.set_error(SculptFailure::ShadowPoisoned);
                return;
            };
            let Some(refreshed) = pick
                .mesh
                .with_sculpted_geometry(shadow, pick.indices.clone())
            else {
                self.set_error(SculptFailure::ShadowShapeMismatch);
                return;
            };
            refreshed.warm_bvh();
            pick.mesh = Arc::new(refreshed);
            pick.dirty_triangles.clear();
        }
        let Ok(mut topology_deltas) = self.topology_deltas.lock() else {
            self.set_error(SculptFailure::WorkerStatePoisoned);
            return;
        };
        topology_deltas.push_back(delta);
        self.geometry_dirty.store(true, Ordering::Release);
    }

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
        pick.dirty_triangles.sort_unstable();
        pick.dirty_triangles.dedup();
        if pick.dirty_triangles.len() > MAX_DYNAMIC_PICK_TRIANGLES {
            let refreshed = {
                let Ok(shadow) = pick.shadow.read() else {
                    self.set_error(SculptFailure::ShadowPoisoned);
                    return;
                };
                pick.mesh
                    .with_sculpted_geometry(shadow.clone(), pick.indices.clone())
            };
            let Some(refreshed) = refreshed else {
                self.set_error(SculptFailure::ShadowShapeMismatch);
                return;
            };
            pick.mesh = Arc::new(refreshed);
            pick.dirty_triangles.clear();
        }
    }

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
        // The frame path holds the publication boundary while draining both output
        // queues. Release the completion lock before taking that boundary, or a full
        // backlog can deadlock producer and UI.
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

    /// Re-queue a drained update the frame path could not apply. Never blocks; a
    /// full sync supersedes queued deltas, sparse ids merge back, and contention
    /// or overflow escalates to a full sync.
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

    /// Mark the next drain authoritative after a GPU-write rejection.
    fn request_full_sync(&self) {
        self.full_sync.store(true, Ordering::Release);
    }

    /// Non-blocking snapshot of published topology deltas, completions and sparse
    /// updates. Returns `Err` when a lock is busy so the caller retries next frame.
    fn take_ordered_outputs(&self) -> Result<SculptOutputSnapshot, ()> {
        let _publish = match self.publish_boundary.try_lock() {
            Ok(publish) => publish,
            Err(TryLockError::WouldBlock) => return Err(()),
            Err(TryLockError::Poisoned(_)) => {
                self.set_error(SculptFailure::WorkerStatePoisoned);
                return Err(());
            }
        };
        let mut topology_deltas = match self.topology_deltas.try_lock() {
            Ok(deltas) => deltas,
            Err(TryLockError::WouldBlock) => return Err(()),
            Err(TryLockError::Poisoned(_)) => {
                self.set_error(SculptFailure::WorkerStatePoisoned);
                return Err(());
            }
        };
        let mut completions = match self.completions.try_lock() {
            Ok(completions) => completions,
            Err(TryLockError::WouldBlock) => return Err(()),
            Err(TryLockError::Poisoned(_)) => {
                self.set_error(SculptFailure::WorkerStatePoisoned);
                return Err(());
            }
        };
        let mut pending = match self.pending_touched.try_lock() {
            Ok(pending) => pending,
            Err(TryLockError::WouldBlock) => return Err(()),
            Err(TryLockError::Poisoned(_)) => {
                self.set_error(SculptFailure::WorkerStatePoisoned);
                return Err(());
            }
        };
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
    /// Mesh state before this stroke, prepared off the UI thread for undo.
    pub(crate) before: Arc<Mesh>,
    /// Mesh state after this stroke, ready for scene commit.
    pub(crate) mesh: Arc<Mesh>,
    /// Display revision sealed by this stroke; later dabs still need restoration.
    pub(crate) geometry_revision: u64,
}

/// Sparse live update accumulated by the worker between UI frames.
pub(crate) struct SculptUpdate {
    pub(crate) touched: Vec<usize>,
    pub(crate) full_sync: bool,
}

/// Persistent worker for one prepared layer.
pub(crate) struct SculptWorker {
    pub(crate) layer_id: SceneMeshId,
    /// Identity of the committed layer geometry this worker is authoritative
    /// for. The UI advances it when a stroke commits changed topology.
    pub(crate) topology_id: u64,
    pub(crate) topology: PreparedSceneTopology,
    pub(crate) world_to_local: Affine3A,
    pub(crate) local_per_world: f32,
    state: Arc<WorkerState>,
    queue: Arc<SculptCommandQueue>,
    /// Avoid sending repeated hover-prime commands for the same local patch.
    last_wall_prime: Mutex<Option<(DVec3, f64)>>,
    worker_thread: Option<JoinHandle<()>>,
}

impl SculptWorker {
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
                        // Desktop builds use `release-unwind`, so a worker panic becomes a
                        // typed failure instead of terminating the viewer. In `panic = "abort"`
                        // builds `catch_unwind` cannot intercept the panic.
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

    /// Test-only worker that panics on its first command, so a test can prove
    /// [`spawn`]'s `catch_unwind` guard reports a typed failure.
    ///
    /// [`spawn`]: SculptWorker::spawn
    #[cfg(test)]
    pub(crate) fn spawn_panicking(session: SculptSession) -> Self {
        let worker = Self::spawn(session);
        worker
            .state
            .panic_on_next_command
            .store(true, Ordering::Release);
        worker
    }

    /// Test-only shorthand for a ball dab with no stroke bearing.
    #[cfg(test)]
    pub(crate) fn try_apply(&self, stroke: BrushStroke, mode: BrushMode) -> bool {
        self.queue
            .push_apply(stroke, mode, SculptTip::Ball, None, DabDose::FULL_DOSE)
    }

    /// Submit one transformed viewport ray sample. Queued movement coalesces
    /// to the latest endpoint while the kernel traces from its last processed
    /// ray; a false return leaves the caller's sample unconsumed.
    pub(crate) fn try_apply_ray_step(&self, step: BrushRayStep) -> bool {
        let accepted = self.queue.push_ray_step(step);
        if accepted {
            if let Ok(mut last_prime) = self.last_wall_prime.lock() {
                *last_prime = None;
            }
        }
        accepted
    }

    #[cfg(test)]
    pub(crate) fn set_queue_paused_for_tests(&self, paused: bool) {
        self.queue.set_paused_for_tests(paused);
    }

    #[cfg(test)]
    pub(crate) fn take_input_trace_for_tests(&self) -> Vec<SculptWorkerInput> {
        self.state
            .input_trace
            .lock()
            .map_or_else(|_| Vec::new(), |mut trace| std::mem::take(&mut *trace))
    }

    /// Queue an ordered ray-path reset before the next physical sample.
    pub(crate) fn try_break_ray_path(&self) -> bool {
        self.queue.push_break_path()
    }

    /// Warm a bounded local opposite-wall cache from the idle hover cursor.
    /// Returns `true` when queued or when the cursor has not moved far enough
    /// to refresh the cached patch.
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

    pub(crate) fn finish_stroke(&self) -> bool {
        self.queue.push_finish()
    }

    pub(crate) fn shadow(&self) -> Arc<RwLock<Vec<Vertex>>> {
        Arc::clone(&self.state.shadow)
    }

    pub(crate) fn has_uncommitted_geometry(&self) -> bool {
        self.state.geometry_dirty.load(Ordering::Acquire)
    }

    pub(crate) fn mark_geometry_committed(&self, geometry_revision: u64) {
        let Ok(_publish) = self.state.publish_boundary.try_lock() else {
            return;
        };
        // A later stroke may already be visible while an older completion lands.
        // Share the publication lock so its dirty flag cannot race this clear.
        if self.state.geometry_revision.load(Ordering::Acquire) == geometry_revision {
            self.state.geometry_dirty.store(false, Ordering::Release);
        }
    }

    /// Copy the latest display arrays when a prepared scene is recreated.
    /// A worker mutation in flight leaves this cold so the caller retries.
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

    /// Read the hit and interpolated normal from one live publication.
    /// `Busy` means a write is in flight and differs from a miss: the caller may
    /// keep its last display pose instead of falling back to the committed mesh.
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

    /// Test-only: true while a sparse vertex update is queued and undrained.
    #[cfg(test)]
    pub(crate) fn has_pending_sparse_update(&self) -> bool {
        self.state.full_sync.load(Ordering::Acquire)
            || self
                .state
                .pending_touched
                .try_lock()
                .is_ok_and(|touched| !touched.is_empty())
    }

    /// Test-only: queue sparse vertex ids as a dab outcome would.
    #[cfg(test)]
    pub(crate) fn queue_sparse_for_tests(&self, touched: Vec<usize>) {
        self.state.record_touched(touched, Vec::new());
    }

    /// Test-only: whether a topology delta is queued and still undrained.
    #[cfg(test)]
    pub(crate) fn has_pending_topology_delta(&self) -> bool {
        self.state
            .topology_deltas
            .try_lock()
            .is_ok_and(|deltas| !deltas.is_empty())
    }

    #[cfg(test)]
    pub(crate) fn queue_topology_delta_for_tests(&self, delta: SculptTopologyDelta) {
        self.state.record_topology(delta);
    }

    #[cfg(test)]
    pub(crate) fn take_update(&self) -> Option<SculptUpdate> {
        // Non-blocking: a contended backlog (and its full-sync flag) stays
        // queued for the next frame instead of stalling the egui frame.
        let Ok(_publish) = self.state.publish_boundary.try_lock() else {
            return None;
        };
        let Ok(mut pending) = self.state.pending_touched.try_lock() else {
            return None;
        };
        let full_sync = self.state.full_sync.swap(false, Ordering::AcqRel);
        let touched = std::mem::take(&mut *pending);
        (full_sync || !touched.is_empty()).then_some(SculptUpdate { touched, full_sync })
    }

    /// Take one pending topology delta without blocking.
    #[cfg(test)]
    pub(crate) fn try_take_topology_delta(&self) -> Result<Option<SculptTopologyDelta>, ()> {
        let _publish = self.state.publish_boundary.try_lock().map_err(|_| ())?;
        let mut deltas = self.state.topology_deltas.try_lock().map_err(|_| ())?;
        Ok(deltas.pop_front())
    }

    #[cfg(test)]
    pub(crate) fn take_completion(&self) -> Option<SculptCompletion> {
        let Ok(_publish) = self.state.publish_boundary.try_lock() else {
            return None;
        };
        let completion = self
            .state
            .completions
            .try_lock()
            .ok()
            .and_then(|mut completions| completions.pop_front());
        if completion.is_some() {
            self.state.completion_wake.notify_one();
        }
        completion
    }

    pub(crate) fn take_error(&self) -> Option<SculptFailure> {
        match self.state.error.try_lock() {
            Ok(mut error) => error.take(),
            Err(TryLockError::WouldBlock) => None,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner().take(),
        }
    }

    /// Re-queue a drained-but-unapplied update after frame-path contention.
    pub(crate) fn restore_update(&self, update: SculptUpdate) {
        self.state.restore_update(update);
    }

    /// Escalate to an authoritative full sync after a GPU-write rejection.
    pub(crate) fn request_full_sync(&self) {
        self.state.request_full_sync();
    }

    /// Drain topology, completions and sparse updates under one publication
    /// boundary so a consumer never sees a completion without its topology.
    pub(crate) fn take_ordered_outputs(&self) -> Result<SculptOutputSnapshot, ()> {
        self.state.take_ordered_outputs()
    }

    /// Test-only: poison the publication boundary to reproduce a panicking
    /// frame path.
    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::panic)]
    pub(crate) fn poison_publication_for_tests(&self) {
        let state = Arc::clone(&self.state);
        let _ = thread::spawn(move || {
            let _guard = state.publish_boundary.lock().expect("publication lock");
            panic!("poison the sculpt publication boundary");
        })
        .join();
    }

    pub(crate) fn is_quiescent(&self) -> bool {
        // Every undrained slot counts: a dab the worker processed but the UI has not
        // flushed (pending touches, full sync, queued completion, topology delta)
        // still blocks Done/undo from discarding the session. On contention report
        // busy.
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

    #[cfg(test)]
    pub(crate) fn wait_until_active(&self, timeout: Duration) -> bool {
        let Ok(state) = self.queue.state.lock() else {
            return false;
        };
        let Ok((_state, _)) = self.queue.wake.wait_timeout_while(state, timeout, |_| {
            !self.queue.active.load(Ordering::Acquire)
        }) else {
            return false;
        };
        self.queue.active.load(Ordering::Acquire)
    }

    #[cfg(test)]
    pub(crate) fn wait_until_idle(&self, timeout: Duration) -> bool {
        let Ok(state) = self.queue.state.lock() else {
            return false;
        };
        let Ok((state, _)) = self.queue.wake.wait_timeout_while(state, timeout, |state| {
            !state.commands.is_empty() || self.queue.active.load(Ordering::Acquire)
        }) else {
            return false;
        };
        state.commands.is_empty() && !self.queue.active.load(Ordering::Acquire)
    }

    #[cfg(test)]
    pub(crate) fn wait_take_completion(&self, timeout: Duration) -> Option<SculptCompletion> {
        let Ok(completions) = self.state.completions.lock() else {
            return None;
        };
        let Ok((completions, _)) =
            self.state
                .completion_wake
                .wait_timeout_while(completions, timeout, |completions| completions.is_empty())
        else {
            return None;
        };
        if completions.is_empty() {
            return None;
        }
        drop(completions);
        let _publish = self.state.publish_boundary.lock().ok()?;
        let mut completions = self.state.completions.lock().ok()?;
        let completion = completions.pop_front();
        if completion.is_some() {
            self.state.completion_wake.notify_one();
        }
        completion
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

// A `#[path]` child module so the tests reach this file's private items.
#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;
