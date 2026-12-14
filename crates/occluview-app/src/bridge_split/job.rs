//! Bridge Split worker: one mailbox per worker, a prepared-source LRU cache, and
//! one scheduler shared by the whole process. Each worker keeps only its newest
//! pending request; results are fenced by session id, generation, and target.
use super::state::{BridgeSplitGuard, BridgeSplitToolError, BridgeSplitWarmGuard};
#[cfg(test)]
use super::state::BridgeSplitTarget;
use glam::Affine3A;
use occluview_core::Mesh;
use occluview_mesh_edit::{
    bridge_split_prepared_mesh_in_world, prepare_bridge_split_source, BridgeSplitRequest,
    CoreBridgeSplitResult, PreparedBridgeSplitSource,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex, Weak};
#[cfg(not(test))]
use std::sync::OnceLock;
use std::thread;

/// Prepared sources kept per worker, keyed by geometry id.
const SOURCE_CACHE_CAPACITY: usize = 8;

/// Preview and warm-up jobs allowed to run at once across the process.
const MAX_ACTIVE_BRIDGE_JOBS: usize = 2;

#[derive(Debug)]
pub(crate) struct BridgeSplitJobInput {
    pub(crate) mesh: Arc<Mesh>,
    pub(crate) transform: Affine3A,
    pub(crate) request: BridgeSplitRequest,
    pub(crate) guard: BridgeSplitGuard,
}

#[derive(Debug)]
pub(crate) struct BridgeSplitJobOutput {
    pub(crate) guard: BridgeSplitGuard,
    pub(crate) result: BridgeSplitJobResult,
}

#[derive(Default)]
struct BridgeSplitSourceCache {
    entries: BTreeMap<u64, Arc<PreparedBridgeSplitSource>>,
    recency: VecDeque<u64>,
}

impl BridgeSplitSourceCache {
    fn get_or_prepare(
        cache: &Mutex<Self>,
        source: &Arc<Mesh>,
        prepare: impl FnOnce(
            Arc<Mesh>,
        ) -> Result<
            PreparedBridgeSplitSource,
            occluview_mesh_edit::CoreBridgeSplitError,
        >,
    ) -> Result<Arc<PreparedBridgeSplitSource>, BridgeSplitToolError> {
        // Keyed by geometry id rather than topology id: sculpting moves vertices
        // without changing the topology, so a cached source must not be reused.
        let geometry_id = source.geometry_id();
        {
            let mut cache = cache
                .lock()
                .map_err(|_| BridgeSplitToolError::WorkerStopped)?;
            if let Some(prepared) = cache.entries.get(&geometry_id) {
                let prepared = Arc::clone(prepared);
                cache.touch(geometry_id);
                return Ok(prepared);
            }
        }

        let prepared = Arc::new(prepare(Arc::clone(source)).map_err(BridgeSplitToolError::from)?);
        let mut cache = cache
            .lock()
            .map_err(|_| BridgeSplitToolError::WorkerStopped)?;
        if let Some(existing) = cache.entries.get(&geometry_id) {
            let existing = Arc::clone(existing);
            cache.touch(geometry_id);
            return Ok(existing);
        }
        cache.entries.insert(geometry_id, Arc::clone(&prepared));
        cache.touch(geometry_id);
        while cache.recency.len() > SOURCE_CACHE_CAPACITY {
            if let Some(evicted) = cache.recency.pop_front() {
                cache.entries.remove(&evicted);
            }
        }
        Ok(prepared)
    }

    fn touch(&mut self, geometry_id: u64) {
        if let Some(position) = self.recency.iter().position(|&id| id == geometry_id) {
            self.recency.remove(position);
        }
        self.recency.push_back(geometry_id);
    }
}

type BridgeSplitJobResult = Result<CoreBridgeSplitResult, BridgeSplitToolError>;
type BridgeSplitComputeFn = dyn Fn(BridgeSplitJobInput) -> BridgeSplitJobResult + Send + Sync;
type BridgeSplitWarmFn = dyn Fn(Arc<Mesh>) -> Result<(), BridgeSplitToolError> + Send + Sync;

pub(super) struct BridgeSplitWarmFailure {
    pub(super) guard: BridgeSplitWarmGuard,
    pub(super) error: BridgeSplitToolError,
}

struct PendingPreview {
    token: Arc<()>,
    input: BridgeSplitJobInput,
}

enum PendingWork {
    Preview(PendingPreview),
    Warm {
        guard: BridgeSplitWarmGuard,
        token: Arc<()>,
        mesh: Arc<Mesh>,
        after_warm: Option<PendingPreview>,
    },
}

impl PendingWork {
    #[cfg(test)]
    fn preview(&self) -> Option<&PendingPreview> {
        match self {
            Self::Preview(preview) => Some(preview),
            Self::Warm { after_warm, .. } => after_warm.as_ref(),
        }
    }
}

#[derive(Clone)]
enum ActiveWork {
    Preview {
        token: Arc<()>,
        guard: BridgeSplitGuard,
    },
    Warm {
        guard: BridgeSplitWarmGuard,
        token: Arc<()>,
    },
}

enum WorkCompletion {
    Preview(BridgeSplitJobResult),
    Warm(Result<(), BridgeSplitToolError>),
}

enum ScheduledWork {
    Preview(PendingPreview),
    Warm {
        guard: BridgeSplitWarmGuard,
        token: Arc<()>,
        mesh: Arc<Mesh>,
    },
}

impl ScheduledWork {
    fn active_work(&self) -> ActiveWork {
        match self {
            Self::Preview(preview) => ActiveWork::Preview {
                token: Arc::clone(&preview.token),
                guard: preview.input.guard,
            },
            Self::Warm { guard, token, .. } => ActiveWork::Warm {
                guard: *guard,
                token: Arc::clone(token),
            },
        }
    }
}

#[derive(Default)]
struct WorkerMailboxState {
    current_token: Option<Arc<()>>,
    active: Vec<ActiveWork>,
    pending: Option<PendingWork>,
    warm_guard: Option<BridgeSplitWarmGuard>,
    warm_token: Option<Arc<()>>,
    warmed_token: Option<Arc<()>>,
    failed_warm_token: Option<Arc<()>>,
    output: Option<BridgeSplitJobOutput>,
    warm_failure: Option<BridgeSplitWarmFailure>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl WorkerMailboxState {
    /// Drop queued work and latched results; active jobs finish on their own.
    fn clear_session(&mut self) {
        self.current_token = None;
        self.pending = None;
        self.warm_guard = None;
        self.warm_token = None;
        self.warmed_token = None;
        self.failed_warm_token = None;
        self.output = None;
        self.warm_failure = None;
        self.wake = None;
    }
}

struct WorkerMailbox {
    id: u64,
    state: Mutex<WorkerMailboxState>,
    compute: Arc<BridgeSplitComputeFn>,
    warm: Arc<BridgeSplitWarmFn>,
}

#[derive(Default)]
struct SchedulerState {
    workers: BTreeMap<u64, Weak<WorkerMailbox>>,
    ready: VecDeque<u64>,
    queued: BTreeSet<u64>,
    active: usize,
    next_worker_id: u64,
}

#[derive(Default)]
struct BridgeSplitScheduler {
    // Mutating paths lock the scheduler first, then a mailbox; mailbox-only
    // reads lock nothing else.
    state: Mutex<SchedulerState>,
}

#[cfg(not(test))]
static BRIDGE_SPLIT_SCHEDULER: OnceLock<Arc<BridgeSplitScheduler>> = OnceLock::new();

#[cfg(not(test))]
fn shared_scheduler() -> Arc<BridgeSplitScheduler> {
    Arc::clone(BRIDGE_SPLIT_SCHEDULER.get_or_init(|| Arc::new(BridgeSplitScheduler::default())))
}

/// Production shares one scheduler for the whole process; under `cfg(test)` each
/// worker gets its own so tests cannot contend for the job limit.
fn worker_scheduler() -> Arc<BridgeSplitScheduler> {
    #[cfg(test)]
    {
        Arc::new(BridgeSplitScheduler::default())
    }
    #[cfg(not(test))]
    {
        shared_scheduler()
    }
}

fn lock_recover<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(crate) struct BridgeSplitWorker {
    scheduler: Arc<BridgeSplitScheduler>,
    mailbox: Arc<WorkerMailbox>,
}

impl Default for BridgeSplitWorker {
    fn default() -> Self {
        Self::spawn()
    }
}

impl BridgeSplitWorker {
    fn spawn() -> Self {
        let source_cache = Arc::new(Mutex::new(BridgeSplitSourceCache::default()));
        let compute = move |input: BridgeSplitJobInput| {
            let prepared = BridgeSplitSourceCache::get_or_prepare(
                &source_cache,
                &input.mesh,
                prepare_bridge_split_source,
            )?;
            bridge_split_prepared_mesh_in_world(&prepared, input.transform, input.request)
                .map_err(BridgeSplitToolError::from)
        };
        Self::spawn_with_compute(compute)
    }

    pub(super) fn spawn_with_compute<F>(compute: F) -> Self
    where
        F: Fn(BridgeSplitJobInput) -> BridgeSplitJobResult + Send + Sync + 'static,
    {
        Self::with_parts(
            Arc::new(compute),
            Arc::new(|mesh| {
                mesh.warm_bvh();
                Ok(())
            }),
            worker_scheduler(),
        )
    }

    fn with_parts(
        compute: Arc<BridgeSplitComputeFn>,
        warm: Arc<BridgeSplitWarmFn>,
        scheduler: Arc<BridgeSplitScheduler>,
    ) -> Self {
        let mut scheduler_state = lock_recover(&scheduler.state);
        let id = loop {
            scheduler_state.next_worker_id = scheduler_state.next_worker_id.wrapping_add(1);
            if scheduler_state.next_worker_id != 0
                && !scheduler_state.workers.contains_key(&scheduler_state.next_worker_id)
            {
                break scheduler_state.next_worker_id;
            }
        };
        let mailbox = Arc::new(WorkerMailbox {
            id,
            state: Mutex::new(WorkerMailboxState::default()),
            compute,
            warm,
        });
        scheduler_state.workers.insert(id, Arc::downgrade(&mailbox));
        drop(scheduler_state);
        Self { scheduler, mailbox }
    }

    /// Queue picking-tree warming through the same bounded scheduler as previews.
    pub(crate) fn warm_source(
        &self,
        mesh: Arc<Mesh>,
        guard: BridgeSplitWarmGuard,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) {
        let mut scheduler = lock_recover(&self.scheduler.state);
        let needs_pump = {
            let mut state = lock_recover(&self.mailbox.state);
            state.wake = Some(wake);
            if state.warm_guard == Some(guard) {
                false
            } else {
                let after_warm = state.pending.take().and_then(|pending| match pending {
                    PendingWork::Preview(preview)
                        if same_session_target(&preview.input.guard, guard) =>
                    {
                        Some(preview)
                    }
                    PendingWork::Warm {
                        guard: pending_guard,
                        after_warm,
                        ..
                    } if pending_guard == guard => after_warm,
                    _ => None,
                });
                let token = Arc::new(());
                state.current_token = after_warm
                    .as_ref()
                    .map(|preview| Arc::clone(&preview.token));
                state.output = None;
                state.warm_failure = None;
                state.warm_guard = Some(guard);
                state.warm_token = Some(Arc::clone(&token));
                state.warmed_token = None;
                state.failed_warm_token = None;
                if mesh.bvh_is_ready() {
                    state.warmed_token = Some(token);
                    state.pending = after_warm.map(PendingWork::Preview);
                } else {
                    state.pending = Some(PendingWork::Warm {
                        guard,
                        token,
                        mesh,
                        after_warm,
                    });
                }
                true
            }
        };
        if needs_pump {
            enqueue_if_ready(&mut scheduler, &self.mailbox);
        }
        let mut wakes = Vec::new();
        pump_scheduler(&self.scheduler, &mut scheduler, &mut wakes);
        drop(scheduler);
        invoke_wakes(wakes);
    }

    #[cfg(test)]
    fn set_wake(&self, wake: Arc<dyn Fn() + Send + Sync>) {
        let _scheduler = lock_recover(&self.scheduler.state);
        lock_recover(&self.mailbox.state).wake = Some(wake);
    }

    pub(crate) fn submit(
        &mut self,
        input: BridgeSplitJobInput,
    ) -> Result<(), BridgeSplitToolError> {
        let mut scheduler = lock_recover(&self.scheduler.state);
        {
            let mut state = lock_recover(&self.mailbox.state);
            if warm_failed_for(&state, &input.guard) {
                return Err(BridgeSplitToolError::WorkerStopped);
            }
            let token = Arc::new(());
            state.current_token = Some(Arc::clone(&token));
            state.output = None;
            let preview = PendingPreview { token, input };
            state.pending = match state.pending.take() {
                Some(PendingWork::Warm {
                    guard,
                    token,
                    mesh,
                    ..
                }) if same_session_target(&preview.input.guard, guard) => Some(PendingWork::Warm {
                    guard,
                    token,
                    mesh,
                    after_warm: Some(preview),
                }),
                _ => Some(PendingWork::Preview(preview)),
            };
        }
        enqueue_if_ready(&mut scheduler, &self.mailbox);
        let mut wakes = Vec::new();
        pump_scheduler(&self.scheduler, &mut scheduler, &mut wakes);
        drop(scheduler);
        invoke_wakes(wakes);
        Ok(())
    }

    /// Invalidate the current session; queued work is discarded, a running job keeps its slot.
    pub(crate) fn cancel(&mut self) {
        let mut scheduler = lock_recover(&self.scheduler.state);
        lock_recover(&self.mailbox.state).clear_session();
        remove_ready(&mut scheduler, self.mailbox.id);
        let mut wakes = Vec::new();
        pump_scheduler(&self.scheduler, &mut scheduler, &mut wakes);
        drop(scheduler);
        invoke_wakes(wakes);
    }

    pub(crate) fn poll(&mut self) -> Vec<BridgeSplitJobOutput> {
        lock_recover(&self.mailbox.state)
            .output
            .take()
            .into_iter()
            .collect()
    }

    pub(super) fn poll_warm_failure(&mut self) -> Option<BridgeSplitWarmFailure> {
        lock_recover(&self.mailbox.state).warm_failure.take()
    }

    #[cfg(test)]
    pub(crate) fn active_guard(&self) -> Option<BridgeSplitGuard> {
        lock_recover(&self.mailbox.state)
            .active
            .iter()
            .find_map(|work| match work {
                ActiveWork::Preview { guard, .. } => Some(*guard),
                ActiveWork::Warm { .. } => None,
            })
    }

    #[cfg(test)]
    pub(crate) fn queued_guard(&self) -> Option<BridgeSplitGuard> {
        lock_recover(&self.mailbox.state)
            .pending
            .as_ref()
            .and_then(PendingWork::preview)
            .map(|preview| preview.input.guard)
    }
}

impl Drop for BridgeSplitWorker {
    fn drop(&mut self) {
        let mut scheduler = lock_recover(&self.scheduler.state);
        if let Some(mailbox) = scheduler
            .workers
            .remove(&self.mailbox.id)
            .and_then(|mailbox| mailbox.upgrade())
        {
            lock_recover(&mailbox.state).clear_session();
        }
        remove_ready(&mut scheduler, self.mailbox.id);
        let mut wakes = Vec::new();
        pump_scheduler(&self.scheduler, &mut scheduler, &mut wakes);
        drop(scheduler);
        invoke_wakes(wakes);
    }
}

impl BridgeSplitScheduler {
    fn finish(
        self: &Arc<Self>,
        worker_id: u64,
        active: ActiveWork,
        completion: WorkCompletion,
    ) {
        let mut scheduler = lock_recover(&self.state);
        scheduler.active = scheduler.active.saturating_sub(1);
        let mut wakes = Vec::new();
        if let Some(mailbox) = scheduler
            .workers
            .get(&worker_id)
            .and_then(Weak::upgrade)
        {
            let warm_failed = {
                let mut state = lock_recover(&mailbox.state);
                complete_mailbox_work(&mut state, active, completion, &mut wakes)
            };
            if warm_failed {
                remove_ready(&mut scheduler, worker_id);
            }
            enqueue_if_ready(&mut scheduler, &mailbox);
        }
        pump_scheduler(self, &mut scheduler, &mut wakes);
        drop(scheduler);
        invoke_wakes(wakes);
    }
}

fn same_active(left: &ActiveWork, right: &ActiveWork) -> bool {
    match (left, right) {
        (ActiveWork::Preview { token: left, .. }, ActiveWork::Preview { token: right, .. }) => {
            Arc::ptr_eq(left, right)
        }
        (ActiveWork::Warm { token: left, .. }, ActiveWork::Warm { token: right, .. }) => {
            Arc::ptr_eq(left, right)
        }
        _ => false,
    }
}

fn token_is(current: &Option<Arc<()>>, token: &Arc<()>) -> bool {
    current
        .as_ref()
        .is_some_and(|candidate| Arc::ptr_eq(candidate, token))
}

fn same_session_target(preview_guard: &BridgeSplitGuard, warm_guard: BridgeSplitWarmGuard) -> bool {
    preview_guard.session_id == warm_guard.session_id && preview_guard.target == warm_guard.target
}

fn warm_failed_for(state: &WorkerMailboxState, preview: &BridgeSplitGuard) -> bool {
    let Some(warm_guard) = state.warm_guard else {
        return false;
    };
    if !same_session_target(preview, warm_guard) {
        return false;
    }
    state
        .warm_token
        .as_ref()
        .zip(state.failed_warm_token.as_ref())
        .is_some_and(|(current, failed)| Arc::ptr_eq(current, failed))
}

fn warm_is_active(state: &WorkerMailboxState, token: &Arc<()>) -> bool {
    state.active.iter().any(|work| {
        matches!(work, ActiveWork::Warm { token: active, .. } if Arc::ptr_eq(active, token))
    })
}

fn complete_mailbox_work(
    state: &mut WorkerMailboxState,
    active: ActiveWork,
    completion: WorkCompletion,
    wakes: &mut Vec<Arc<dyn Fn() + Send + Sync>>,
) -> bool {
    state.active.retain(|candidate| !same_active(candidate, &active));
    match active {
        ActiveWork::Preview { token, guard } => {
            if token_is(&state.current_token, &token) {
                let result = match completion {
                    WorkCompletion::Preview(result) => result,
                    WorkCompletion::Warm(_) => Err(BridgeSplitToolError::WorkerStopped),
                };
                state.output = Some(BridgeSplitJobOutput { guard, result });
                if let Some(wake) = state.wake.as_ref() {
                    wakes.push(Arc::clone(wake));
                }
            }
            false
        }
        ActiveWork::Warm { guard, token } => {
            if state.warm_guard != Some(guard) || !token_is(&state.warm_token, &token) {
                if let Some(wake) = state.wake.as_ref() {
                    wakes.push(Arc::clone(wake));
                }
                return false;
            }
            let failed = !matches!(&completion, WorkCompletion::Warm(Ok(())));
            match completion {
                WorkCompletion::Warm(Ok(())) => {
                    state.warmed_token = Some(Arc::clone(&token));
                    state.failed_warm_token = None;
                }
                WorkCompletion::Warm(Err(error)) => {
                    state.warmed_token = None;
                    state.failed_warm_token = Some(Arc::clone(&token));
                    state.current_token = None;
                    state.pending = None;
                    state.output = None;
                    state.warm_failure = Some(BridgeSplitWarmFailure { guard, error });
                }
                WorkCompletion::Preview(_) => {
                    state.warmed_token = None;
                    state.failed_warm_token = Some(Arc::clone(&token));
                    state.current_token = None;
                    state.pending = None;
                    state.output = None;
                    state.warm_failure = Some(BridgeSplitWarmFailure {
                        guard,
                        error: BridgeSplitToolError::WorkerStopped,
                    });
                }
            }
            if let Some(wake) = state.wake.as_ref() {
                wakes.push(Arc::clone(wake));
            }
            failed
        }
    }
}

fn remove_ready(scheduler: &mut SchedulerState, worker_id: u64) {
    if scheduler.queued.remove(&worker_id) {
        scheduler.ready.retain(|queued_id| *queued_id != worker_id);
    }
}

fn enqueue_if_ready(scheduler: &mut SchedulerState, mailbox: &WorkerMailbox) {
    let state = lock_recover(&mailbox.state);
    let ready = match state.pending.as_ref() {
        Some(PendingWork::Warm { token, .. }) => {
            !token_is(&state.warmed_token, token)
                && !token_is(&state.failed_warm_token, token)
                && !warm_is_active(&state, token)
                && token_is(&state.warm_token, token)
        }
        Some(PendingWork::Preview(preview)) => preview_is_ready(&state, preview),
        None => false,
    };
    drop(state);
    if ready && scheduler.queued.insert(mailbox.id) {
        scheduler.ready.push_back(mailbox.id);
    }
}

fn preview_is_ready(state: &WorkerMailboxState, preview: &PendingPreview) -> bool {
    let waiting_for_warm = state.warm_guard.is_some_and(|guard| {
        same_session_target(&preview.input.guard, guard)
            && !state
                .warm_token
                .as_ref()
                .is_some_and(|token| token_is(&state.warmed_token, token))
    });
    let same_session_active = state.active.iter().any(|work| {
        matches!(
            work,
            ActiveWork::Preview { guard, .. }
                if guard.session_id == preview.input.guard.session_id
        )
    });
    !waiting_for_warm && !same_session_active
}

fn take_ready_work(state: &mut WorkerMailboxState) -> Option<ScheduledWork> {
    match state.pending.take()? {
        PendingWork::Warm {
            guard,
            token,
            mesh,
            after_warm,
        } => {
            if state.warm_guard != Some(guard) || !token_is(&state.warm_token, &token) {
                return None;
            }
            if token_is(&state.warmed_token, &token) || warm_is_active(state, &token) {
                state.pending = after_warm.map(PendingWork::Preview);
                return take_ready_work(state);
            }
            if token_is(&state.failed_warm_token, &token) {
                return None;
            }
            state.pending = after_warm.map(PendingWork::Preview);
            Some(ScheduledWork::Warm {
                guard,
                token,
                mesh,
            })
        }
        PendingWork::Preview(preview) => {
            if !preview_is_ready(state, &preview) {
                state.pending = Some(PendingWork::Preview(preview));
                return None;
            }
            Some(ScheduledWork::Preview(preview))
        }
    }
}

fn launch_work(
    scheduler: &Arc<BridgeSplitScheduler>,
    mailbox: &Arc<WorkerMailbox>,
    work: ScheduledWork,
) -> Result<(), std::io::Error> {
    let scheduler = Arc::clone(scheduler);
    let worker_id = mailbox.id;
    let active = work.active_work();
    let compute = Arc::clone(&mailbox.compute);
    let warm = Arc::clone(&mailbox.warm);
    let _detached = thread::Builder::new()
        .name("bridge-split".to_string())
        .spawn(move || match work {
            ScheduledWork::Preview(preview) => {
                // A panicking compute must not break the scheduler.
                let result = catch_unwind(AssertUnwindSafe(|| (compute)(preview.input)))
                    .unwrap_or(Err(BridgeSplitToolError::WorkerStopped));
                scheduler.finish(worker_id, active, WorkCompletion::Preview(result));
            }
            ScheduledWork::Warm { mesh, .. } => {
                // A panicking warm must not break the scheduler.
                let result = catch_unwind(AssertUnwindSafe(|| (warm)(mesh)))
                    .unwrap_or(Err(BridgeSplitToolError::WorkerStopped));
                scheduler.finish(worker_id, active, WorkCompletion::Warm(result));
            }
        })?;
    Ok(())
}

fn pump_scheduler(
    scheduler_arc: &Arc<BridgeSplitScheduler>,
    scheduler: &mut SchedulerState,
    wakes: &mut Vec<Arc<dyn Fn() + Send + Sync>>,
) {
    while scheduler.active < MAX_ACTIVE_BRIDGE_JOBS {
        let Some(worker_id) = scheduler.ready.pop_front() else {
            break;
        };
        scheduler.queued.remove(&worker_id);
        let Some(mailbox) = scheduler.workers.get(&worker_id).and_then(Weak::upgrade) else {
            scheduler.workers.remove(&worker_id);
            continue;
        };
        let work = take_ready_work(&mut lock_recover(&mailbox.state));
        let Some(work) = work else {
            continue;
        };
        let active = work.active_work();
        lock_recover(&mailbox.state).active.push(active.clone());
        scheduler.active += 1;
        if launch_work(scheduler_arc, &mailbox, work).is_err() {
            scheduler.active = scheduler.active.saturating_sub(1);
            let completion = match &active {
                ActiveWork::Preview { .. } => {
                    WorkCompletion::Preview(Err(BridgeSplitToolError::WorkerStopped))
                }
                ActiveWork::Warm { .. } => {
                    WorkCompletion::Warm(Err(BridgeSplitToolError::WorkerStopped))
                }
            };
            let warm_failed = {
                let mut state = lock_recover(&mailbox.state);
                complete_mailbox_work(&mut state, active, completion, wakes)
            };
            if warm_failed {
                remove_ready(scheduler, worker_id);
            }
        }
        enqueue_if_ready(scheduler, &mailbox);
    }
}

fn invoke_wakes(wakes: Vec<Arc<dyn Fn() + Send + Sync>>) {
    for wake in wakes {
        let _ = catch_unwind(AssertUnwindSafe(|| wake()));
    }
}

#[cfg(test)]
mod tests;
