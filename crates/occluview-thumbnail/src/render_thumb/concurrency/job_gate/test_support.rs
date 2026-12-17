//! Test-only helpers for thumbnail job gate inspection and observed enqueue.

use std::panic::{self, AssertUnwindSafe};
use std::time::{Duration, Instant};

use super::super::ThumbnailJobPermit;
use super::super::lock_recover;
use super::ThumbnailJobGate;

fn deadline_after(timeout: Duration) -> Instant {
    let now = Instant::now();
    now.checked_add(timeout).unwrap_or(now)
}

impl ThumbnailJobGate {
    /// Number of active thumbnail jobs, for assertions.
    pub(in crate::render_thumb) fn active_jobs(&self) -> usize {
        lock_recover(&self.inner.state).active_jobs
    }

    /// Acquires a lane with a relative timeout.
    pub(in crate::render_thumb) fn acquire_timeout(
        &self,
        timeout: Duration,
    ) -> Option<ThumbnailJobPermit> {
        self.acquire_by(deadline_after(timeout))
    }

    /// Acquires a lane with a relative timeout and a queued-waiter signal.
    pub(in crate::render_thumb) fn acquire_timeout_observed(
        &self,
        timeout: Duration,
        on_queued: impl FnOnce(),
    ) -> Option<ThumbnailJobPermit> {
        self.acquire_by_observed(deadline_after(timeout), on_queued)
    }

    /// Acquires a lane and signals after the waiter is queued, before blocking.
    pub(in crate::render_thumb) fn acquire_by_observed(
        &self,
        deadline: Instant,
        on_queued: impl FnOnce(),
    ) -> Option<ThumbnailJobPermit> {
        let mut state = lock_recover(&self.inner.state);
        let ticket = Self::enqueue_waiter(&mut state);
        drop(state);
        on_queued();
        let state = lock_recover(&self.inner.state);
        self.wait_for_turn(state, ticket, deadline)
    }

    /// Whether no waiter is currently queued.
    pub(in crate::render_thumb) fn waiters_are_empty(&self) -> bool {
        lock_recover(&self.inner.state).waiters.is_empty()
    }

    /// Poisons the gate state mutex to exercise lock recovery.
    pub(in crate::render_thumb) fn poison_state_for_test(&self) {
        drop(panic::catch_unwind(AssertUnwindSafe(|| {
            let _guard = self
                .inner
                .state
                .lock()
                .expect("fresh job gate mutex is not poisoned");
            panic!("intentionally poison the job gate lock for the recovery test");
        })));
    }
}
