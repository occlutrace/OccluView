//! Test-only wrappers for thumbnail concurrency primitives.

use std::time::{Duration, Instant};

use occluview_render::{AdapterPolicy, Offscreen, RenderDeadline};

use crate::ThumbnailError;

use super::super::{ThumbnailAttempt, ThumbnailRequestKey};
use super::job::{
    ThumbnailJobOutcome, ThumbnailJobProgress, run_thumbnail_job_in_gate,
    run_thumbnail_job_with_permit,
};
use super::job_gate::ThumbnailJobGate;
use super::render_coalesced_thumbnail_by;
use super::renderer_pool::ThumbnailRendererPool;

fn test_deadline_after(timeout: Duration) -> Instant {
    let now = Instant::now();
    now.checked_add(timeout).unwrap_or(now)
}

/// Runs or joins a coalesced render with a relative timeout.
pub(in crate::render_thumb) fn render_coalesced_thumbnail(
    key: ThumbnailRequestKey,
    timeout: Duration,
    render: impl FnOnce() -> ThumbnailAttempt,
) -> ThumbnailAttempt {
    render_coalesced_thumbnail_by(key, test_deadline_after(timeout), render)
}

struct FollowerNotice<F: FnOnce()> {
    on_drop: Option<F>,
}

impl<F: FnOnce()> FollowerNotice<F> {
    fn disarm(&mut self) {
        let _ = self.on_drop.take();
    }
}

impl<F: FnOnce()> Drop for FollowerNotice<F> {
    fn drop(&mut self) {
        if let Some(callback) = self.on_drop.take() {
            callback();
        }
    }
}

/// Runs or joins a coalesced render and notices a waiting follower.
pub(in crate::render_thumb) fn render_coalesced_thumbnail_with_follower_notice(
    key: ThumbnailRequestKey,
    timeout: Duration,
    render: impl FnOnce() -> ThumbnailAttempt,
    on_follower_wait: impl FnOnce(),
) -> ThumbnailAttempt {
    let mut notice = FollowerNotice {
        on_drop: Some(on_follower_wait),
    };
    let guarded_render = move || {
        // A leader runs the producer, so only an uncalled follower closure fires the notice.
        notice.disarm();
        render()
    };
    render_coalesced_thumbnail_by(key, test_deadline_after(timeout), guarded_render)
}

/// Runs a thumbnail job within a relative timeout.
pub(in crate::render_thumb) fn run_thumbnail_job_within<T, F>(
    gate: &ThumbnailJobGate,
    timeout: Duration,
    work: F,
) -> ThumbnailJobOutcome<T>
where
    T: Send + 'static,
    F: FnOnce(std::sync::mpsc::SyncSender<ThumbnailJobProgress<T>>) + Send + 'static,
{
    run_thumbnail_job_in_gate(gate, test_deadline_after(timeout), work)
}

/// Runs a thumbnail job, signalling after its lane waiter is queued.
pub(in crate::render_thumb) fn run_thumbnail_job_within_observed<T, F>(
    gate: &ThumbnailJobGate,
    timeout: Duration,
    on_queued: impl FnOnce(),
    work: F,
) -> ThumbnailJobOutcome<T>
where
    T: Send + 'static,
    F: FnOnce(std::sync::mpsc::SyncSender<ThumbnailJobProgress<T>>) + Send + 'static,
{
    let deadline = test_deadline_after(timeout);
    let Some(permit) = gate.acquire_by_observed(deadline, on_queued) else {
        return ThumbnailJobOutcome::SetupTimedOut;
    };
    run_thumbnail_job_with_permit(permit, deadline, work)
}

impl ThumbnailRendererPool {
    /// Checks out an offscreen renderer with a relative budget.
    pub(in crate::render_thumb) fn checkout_renderer_within_budget(
        &self,
        budget: Duration,
    ) -> Result<Offscreen, ThumbnailError> {
        self.checkout_renderer(RenderDeadline::after(budget), AdapterPolicy::FallbackOnly)
    }
}
