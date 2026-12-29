//! Thumbnail concurrency layer: request coalescing, job permits and pooled offscreen renderers.
//! Mutex locks recover poisoned guards instead of failing.

mod inflight;
mod job;
mod job_gate;
mod renderer_pool;

#[cfg(test)]
pub(super) mod test_support;

#[cfg(test)]
mod tests;

use std::sync::{Mutex, MutexGuard, PoisonError};

pub(super) use inflight::render_coalesced_thumbnail_by;
pub(super) use job::{
    ThumbnailJobOutcome, ThumbnailJobProgress, run_thumbnail_job_by_deadline,
    run_thumbnail_job_with_permit, send_thumbnail_job_finished,
};
pub(super) use job_gate::{ThumbnailJobGate, ThumbnailJobPermit};
pub(super) use renderer_pool::ThumbnailRendererPool;

/// Lock a thumbnail mutex, recovering a poisoned guard.
fn lock_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
