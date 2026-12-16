//! Thumbnail concurrency layer: request coalescing, job permits and pooled offscreen renderers.
//! Mutex locks recover poisoned guards instead of failing.

mod inflight;
mod job;
mod job_gate;
mod renderer_pool;

#[cfg(test)]
mod tests;

use std::sync::{Mutex, MutexGuard, PoisonError};

#[cfg(test)]
pub(super) use inflight::render_coalesced_thumbnail;
pub(super) use inflight::render_coalesced_thumbnail_by;
#[cfg(test)]
pub(super) use inflight::render_coalesced_thumbnail_with_follower_notice;
#[cfg(test)]
use job::run_thumbnail_job_within;
pub(super) use job::{
    ThumbnailJobOutcome, ThumbnailJobProgress, run_thumbnail_job_by_deadline,
    run_thumbnail_job_with_permit,
};
#[cfg(test)]
use job_gate::default_thumbnail_job_capacity;
pub(super) use job_gate::{ThumbnailJobGate, ThumbnailJobPermit};
pub(super) use renderer_pool::ThumbnailRendererPool;
#[cfg(test)]
use renderer_pool::{ThumbnailRendererLease, default_thumbnail_renderer_pool_size};

/// Lock a thumbnail mutex, recovering a poisoned guard.
fn lock_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
