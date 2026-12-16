//! Lane-limited gate for concurrent thumbnail render jobs.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::time::Instant;

#[cfg(test)]
use std::time::Duration;

use super::lock_recover;

// Explorer requests about twelve thumbnails at once.
const MAX_THUMBNAIL_JOB_LANES: usize = 12;

pub(in crate::render_thumb) struct ThumbnailJobGate {
    pub(super) inner: Arc<ThumbnailJobGateInner>,
}

pub(super) struct ThumbnailJobGateInner {
    pub(super) state: Mutex<ThumbnailJobGateState>,
    ready: Condvar,
    max_jobs: usize,
}

#[derive(Default)]
pub(super) struct ThumbnailJobGateState {
    active_jobs: usize,
    next_ticket: u64,
    pub(super) waiters: VecDeque<u64>,
}

impl ThumbnailJobGateState {
    fn remove_waiter(&mut self, ticket: u64) {
        if let Some(position) = self.waiters.iter().position(|queued| *queued == ticket) {
            // Position came from iter().position, the removed ticket is unused.
            let _ = self.waiters.remove(position);
        }
    }
}

pub(in crate::render_thumb) struct ThumbnailJobPermit {
    gate: Arc<ThumbnailJobGateInner>,
}

static THUMBNAIL_JOB_GATE: OnceLock<ThumbnailJobGate> = OnceLock::new();

impl ThumbnailJobGate {
    pub(in crate::render_thumb) fn shared() -> &'static Self {
        THUMBNAIL_JOB_GATE.get_or_init(|| Self::new(default_thumbnail_job_capacity()))
    }

    pub(in crate::render_thumb) fn new(max_jobs: usize) -> Self {
        Self {
            inner: Arc::new(ThumbnailJobGateInner {
                state: Mutex::new(ThumbnailJobGateState::default()),
                ready: Condvar::new(),
                max_jobs: max_jobs.max(1),
            }),
        }
    }

    #[cfg(test)]
    pub(in crate::render_thumb) fn active_jobs(&self) -> usize {
        lock_recover(&self.inner.state).active_jobs
    }

    #[cfg(test)]
    pub(in crate::render_thumb) fn acquire_timeout(
        &self,
        timeout: Duration,
    ) -> Option<ThumbnailJobPermit> {
        let now = Instant::now();
        self.acquire_by(now.checked_add(timeout).unwrap_or(now))
    }

    /// Waits for a lane until `deadline`; `None` if it expires first.
    pub(in crate::render_thumb) fn acquire_by(
        &self,
        deadline: Instant,
    ) -> Option<ThumbnailJobPermit> {
        let mut state = lock_recover(&self.inner.state);
        let ticket = state.next_ticket;
        state.next_ticket = state.next_ticket.wrapping_add(1);
        state.waiters.push_back(ticket);

        loop {
            if Instant::now() >= deadline {
                state.remove_waiter(ticket);
                self.inner.ready.notify_all();
                return None;
            }
            if state.active_jobs < self.inner.max_jobs
                && state.waiters.front().copied() == Some(ticket)
            {
                // Front was checked equal to this ticket above, pop removes it.
                let _ = state.waiters.pop_front();
                state.active_jobs += 1;
                self.inner.ready.notify_all();
                return Some(ThumbnailJobPermit {
                    gate: self.inner.clone(),
                });
            }

            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                state.remove_waiter(ticket);
                self.inner.ready.notify_all();
                return None;
            };

            let (next_state, _) = self
                .inner
                .ready
                .wait_timeout(state, remaining)
                .unwrap_or_else(PoisonError::into_inner);
            state = next_state;
        }
    }
}

impl ThumbnailJobGateInner {
    fn release(&self) {
        let mut state = lock_recover(&self.state);
        state.active_jobs = state.active_jobs.saturating_sub(1);
        self.ready.notify_all();
    }
}

impl Drop for ThumbnailJobPermit {
    fn drop(&mut self) {
        self.gate.release();
    }
}

pub(super) const fn default_thumbnail_job_capacity() -> usize {
    MAX_THUMBNAIL_JOB_LANES
}
