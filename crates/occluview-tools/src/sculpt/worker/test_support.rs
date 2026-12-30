//! Test-only helpers on `SculptWorker` for queue, update and completion inspection.

use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(test)]
use occluview_render::SculptTopologyDelta;

use crate::sculpt::kernel::BrushMode;
use crate::sculpt::kernel::test_support::BrushStroke;
use crate::sculpt::tool::SculptTip;
use crate::test_support::SculptWorkerInput;

#[cfg(test)]
use super::SculptUpdate;
use super::queue::SculptCommandQueue;
use super::{SculptCommand, SculptCompletion, SculptFailure, SculptWorker};

fn paused_queues() -> &'static Mutex<HashSet<usize>> {
    static PAUSED: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();
    PAUSED.get_or_init(|| Mutex::new(HashSet::new()))
}

fn paused_waiters() -> &'static (Mutex<HashSet<usize>>, Condvar) {
    static WAITERS: OnceLock<(Mutex<HashSet<usize>>, Condvar)> = OnceLock::new();
    WAITERS.get_or_init(|| (Mutex::new(HashSet::new()), Condvar::new()))
}

fn queue_id(queue: &SculptCommandQueue) -> usize {
    std::ptr::from_ref(queue) as usize
}

fn queue_paused(queue: &SculptCommandQueue) -> bool {
    paused_queues()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .contains(&queue_id(queue))
}

fn clear_paused_for_test(queue: &SculptCommandQueue) {
    let id = queue_id(queue);
    paused_queues()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&id);
    let (waiters, changed) = paused_waiters();
    waiters
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&id);
    changed.notify_all();
}

fn next_command_for_tests(queue: &SculptCommandQueue) -> Option<SculptCommand> {
    loop {
        queue.wake.notify_all();
        let Ok(mut state) = queue.state.lock() else {
            return queue.next_command();
        };
        if state.shutdown {
            return None;
        }
        if queue_paused(queue) {
            let id = queue_id(queue);
            let (waiters, changed) = paused_waiters();
            waiters
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(id);
            changed.notify_all();
            let waited = queue.wake.wait(state);
            waiters
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .remove(&id);
            changed.notify_all();
            if waited.is_err() {
                queue.report_failure();
                return None;
            }
            continue;
        }
        if let Some(command) = state.commands.pop_front() {
            queue.active.store(true, Ordering::Release);
            queue.wake.notify_all();
            return Some(command);
        }
        if queue.wake.wait(state).is_err() {
            queue.report_failure();
            return None;
        }
    }
}

impl SculptCommandQueue {
    /// Test-only queue with no shared error slot.
    #[cfg(test)]
    pub(crate) fn new() -> Self {
        Self::with_error(Arc::new(Mutex::new(None)))
    }

    /// Test-only queue that fills after a few samples.
    #[cfg(test)]
    pub(crate) fn with_limits(ray_limit: usize, command_limit: usize) -> Self {
        let queue = Self::new();
        queue.set_limits(ray_limit, command_limit);
        queue
    }

    /// Test-only: bounds small enough for a test to reach.
    fn set_limits(&self, ray_limit: usize, command_limit: usize) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.ray_limit = ray_limit;
        state.command_limit = command_limit;
    }
}

impl SculptWorker {
    /// Test-only worker whose command loop can be paused between commands.
    pub fn spawn_for_tests(session: crate::sculpt::tool::SculptSession) -> Self {
        Self::spawn_for_tests_observed(session, || {})
    }

    /// Test-only worker that signals when a geometry update starts.
    #[cfg(test)]
    pub(super) fn spawn_for_tests_with_geometry_hook(
        session: crate::sculpt::tool::SculptSession,
        on_geometry_update: impl FnMut() + Send + 'static,
    ) -> Self {
        Self::spawn_for_tests_observed(session, on_geometry_update)
    }

    fn spawn_for_tests_observed(
        session: crate::sculpt::tool::SculptSession,
        on_geometry_update: impl FnMut() + Send + 'static,
    ) -> Self {
        let layer_id = session.layer_id;
        let topology_id = session.topology_id;
        let topology = session.topology;
        let world_to_local = session.world_to_local;
        let local_per_world = session.local_per_world;
        let error = Arc::new(Mutex::new(None));
        let state = Arc::new(super::build_worker_state(&session, Arc::clone(&error)));
        let queue = Arc::new(SculptCommandQueue::with_error(error));
        let worker_thread =
            spawn_worker_thread_for_tests(session, &queue, &state, on_geometry_update);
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

    /// Test-only worker whose thread panics immediately after starting.
    #[cfg(test)]
    pub(super) fn spawn_panicking(session: crate::sculpt::tool::SculptSession) -> Self {
        let layer_id = session.layer_id;
        let topology_id = session.topology_id;
        let topology = session.topology;
        let world_to_local = session.world_to_local;
        let local_per_world = session.local_per_world;
        let error = Arc::new(Mutex::new(None));
        let state = Arc::new(super::build_worker_state(&session, Arc::clone(&error)));
        let queue = Arc::new(SculptCommandQueue::with_error(error));
        let worker_state = Arc::clone(&state);
        let worker_queue = Arc::clone(&queue);
        let worker_thread = thread::Builder::new()
            .name("occluview-sculpt-panic-test".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    panic!("sculpt worker body panicked for the test");
                }));
                let payload = result
                    .err()
                    .unwrap_or_else(|| Box::new("sculpt worker panic payload missing"));
                super::record_worker_panic(payload, &worker_state, &worker_queue);
                clear_paused_for_test(&worker_queue);
            })
            .ok();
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

    /// Queues a test dab along the stroke's view ray.
    pub fn try_apply(&self, stroke: BrushStroke, mode: BrushMode) -> bool {
        let view = glam::Vec3::from_array(stroke.view_dir).normalize_or_zero();
        let center = glam::Vec3::from_array(stroke.center);
        let origin = center - view * (stroke.radius_mm * 2.0 + 1.0);
        self.try_apply_ray_step(crate::sculpt::kernel::BrushRayStep {
            origin: origin.to_array(),
            direction: view.to_array(),
            near_mm: 0.0,
            far_mm: 1.0e6,
            clip_plane: None,
            radius_mm: stroke.radius_mm,
            strength: stroke.strength,
            mode,
            tip: SculptTip::Ball,
            axis: None,
            hold: true,
            preserve_skirt: false,
            at_ms: wall_input_ms(),
        })
    }

    /// Lets `ray_limit` samples of one stroke wait, so that a test can fill the queue.
    pub fn limit_stroke_backlog_for_tests(&self, ray_limit: usize) {
        self.queue.set_limits(ray_limit, super::MAX_QUEUED_COMMANDS);
    }

    /// Pauses or resumes command popping for deterministic frame tests.
    pub fn set_queue_paused_for_tests(&self, paused: bool) {
        let pausable = self.worker_thread.as_ref().is_some_and(|thread| {
            thread
                .thread()
                .name()
                .is_some_and(|name| name.starts_with("occluview-sculpt-test-worker"))
        });
        let Ok(_state) = self.queue.state.lock() else {
            clear_paused_for_test(&self.queue);
            self.queue.wake.notify_all();
            return;
        };
        let mut queues = paused_queues()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if paused && pausable {
            queues.insert(queue_id(&self.queue));
        } else {
            queues.remove(&queue_id(&self.queue));
        }
        drop(queues);
        self.queue.wake.notify_all();
    }

    /// Waits until a pausable test worker blocks in the paused queue wait.
    pub fn wait_until_paused_for_tests(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let id = queue_id(&self.queue);
        let (waiters, changed) = paused_waiters();
        let mut waiting = waiters
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        loop {
            if waiting.contains(&id) {
                return true;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return false;
            }
            let (next, result) = changed
                .wait_timeout(waiting, remaining)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            waiting = next;
            if result.timed_out() {
                return waiting.contains(&id);
            }
        }
    }

    /// Returns the currently queued worker inputs in queue order.
    pub fn queued_input_trace_for_tests(&self) -> Vec<SculptWorkerInput> {
        let Ok(state) = self.queue.state.lock() else {
            return Vec::new();
        };
        state
            .commands
            .iter()
            .filter_map(|command| match command {
                SculptCommand::RayStep { step, .. } => Some(SculptWorkerInput::Ray {
                    mode: step.mode,
                    hold: step.hold,
                    preserve_skirt: step.preserve_skirt,
                    elapsed_ms: 0.0,
                }),
                SculptCommand::BreakPath { .. } => Some(SculptWorkerInput::BreakPath),
                SculptCommand::Finish => Some(SculptWorkerInput::Finish),
                SculptCommand::PrimeWallRegion { .. } => None,
            })
            .collect()
    }

    /// Whether a sparse vertex update or full sync is waiting to drain.
    pub fn has_pending_vertex_update(&self) -> bool {
        self.state.full_sync.load(Ordering::Acquire)
            || self
                .state
                .pending_touched
                .try_lock()
                .is_ok_and(|touched| !touched.is_empty())
    }

    /// Records sparse touched vertices as if one dab had published them.
    pub fn queue_sparse_for_tests(&self, touched: Vec<usize>) {
        self.state.record_touched(touched, Vec::new());
    }

    /// Whether a topology delta is waiting to drain.
    pub fn has_pending_topology_delta(&self) -> bool {
        self.state
            .topology_deltas
            .try_lock()
            .is_ok_and(|deltas| !deltas.is_empty())
    }

    #[cfg(test)]
    pub(super) fn queue_topology_delta_for_tests(&self, delta: SculptTopologyDelta) {
        self.state.record_topology(delta);
    }

    #[cfg(test)]
    pub(super) fn take_update(&self) -> Option<SculptUpdate> {
        // Non-blocking: a contended backlog stays queued for the next frame.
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

    #[cfg(test)]
    pub(super) fn try_take_topology_delta(&self) -> Result<Option<SculptTopologyDelta>, ()> {
        let _publish = self.state.publish_boundary.try_lock().map_err(|_| ())?;
        let mut deltas = self.state.topology_deltas.try_lock().map_err(|_| ())?;
        Ok(deltas.pop_front())
    }

    #[cfg(test)]
    pub(super) fn take_completion(&self) -> Option<SculptCompletion> {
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

    /// Test-only helper: poison the publication boundary lock.
    ///
    /// # Panics
    ///
    /// A helper thread deliberately panics to poison the publication boundary lock;
    /// this method joins it and does not propagate the panic.
    #[allow(
        clippy::expect_used,
        clippy::panic,
        clippy::unwrap_used,
        reason = "Test-support helper compiled for workspace tests."
    )]
    pub fn poison_publication_for_tests(&self) {
        let state = Arc::clone(&self.state);
        drop(
            thread::spawn(move || {
                let _guard = state.publish_boundary.lock().expect("publication lock");
                panic!("poison the sculpt publication boundary");
            })
            .join(),
        );
    }

    /// Waits until the queue and active command become idle, bounded by `timeout`.
    pub fn wait_until_idle(&self, timeout: Duration) -> bool {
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

    /// Waits for and removes one stroke completion, bounded by `timeout`.
    pub fn wait_take_completion(&self, timeout: Duration) -> Option<SculptCompletion> {
        let completions = self.state.completions.lock().ok()?;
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

    /// Waits until a terminal worker error is latched, bounded by `timeout`.
    pub fn wait_for_error(&self, timeout: Duration) -> bool {
        let Ok(state) = self.queue.state.lock() else {
            return self.state.has_error();
        };
        if self.state.has_error() {
            return true;
        }
        let Ok((_state, _)) = self
            .queue
            .wake
            .wait_timeout_while(state, timeout, |_| !self.state.has_error())
        else {
            return self.state.has_error();
        };
        self.state.has_error()
    }
}

fn spawn_worker_thread_for_tests(
    session: crate::sculpt::tool::SculptSession,
    queue: &Arc<SculptCommandQueue>,
    state: &Arc<super::WorkerState>,
    on_geometry_update: impl FnMut() + Send + 'static,
) -> Option<thread::JoinHandle<()>> {
    let worker_queue = Arc::clone(queue);
    let worker_state = Arc::clone(state);
    let pool_threads = thread::available_parallelism().map_or(1, |count| {
        count
            .get()
            .saturating_sub(1)
            .clamp(1, super::MAX_KERNEL_POOL_THREADS)
    });
    let spawn_result = match rayon::ThreadPoolBuilder::new()
        .num_threads(pool_threads)
        .thread_name(|index| format!("occluview-sculpt-test-kernel-{index}"))
        .build()
    {
        Ok(pool) => thread::Builder::new()
            .name("occluview-sculpt-test-worker".to_string())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    super::run::run_worker_with(
                        session,
                        Arc::clone(&worker_queue),
                        Arc::clone(&worker_state),
                        pool,
                        next_command_for_tests,
                        on_geometry_update,
                    );
                }));
                if let Err(payload) = result {
                    super::record_worker_panic(payload, &worker_state, &worker_queue);
                }
                clear_paused_for_test(&worker_queue);
                worker_queue.mark_idle();
                worker_queue.wake.notify_all();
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

/// Input time of a test pointer sample: each a second after the one before it, so none joins
/// another into one path.
#[cfg(test)]
pub(crate) fn next_test_input_ms() -> f64 {
    static SAMPLES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let sample = SAMPLES.fetch_add(1, Ordering::Relaxed);
    f64::from(sample) * 1000.0
}

/// Input time of a held test dab: the clock of the test run, so that dabs sent back to back
/// carry the little dose a real hold that short would.
fn wall_input_ms() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}
