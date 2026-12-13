// Poison-recovery tests panic while holding a lock on purpose, so panic-family
// lints are allowed in tests only.
#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used, clippy::panic))]

mod inflight;
mod job;
mod job_gate;
mod renderer_pool;

#[cfg(test)]
mod deadline_tests;
#[cfg(test)]
mod recovery_tests;

use super::Mutex;
#[cfg(test)]
use super::{Duration, ThumbnailAttempt, ThumbnailError};
#[cfg(test)]
use std::panic::{self, AssertUnwindSafe};
use std::sync::{MutexGuard, PoisonError};
#[cfg(test)]
use std::sync::{Arc, mpsc};
#[cfg(test)]
use std::time::Instant;

#[cfg(test)]
pub(super) use inflight::render_coalesced_thumbnail;
#[cfg(test)]
pub(super) use inflight::render_coalesced_thumbnail_with_follower_notice;
pub(super) use inflight::{InflightThumbnail, render_coalesced_thumbnail_by};
use job::finished_message_outcome;
#[cfg(test)]
use job::run_thumbnail_job_within;
pub(super) use job::{
    ThumbnailJobOutcome, ThumbnailJobProgress, run_thumbnail_job_with_permit, run_thumbnail_job_by_deadline,
};
pub(super) use job_gate::{ThumbnailJobGate, ThumbnailJobPermit};
use job_gate::default_thumbnail_job_capacity;
pub(super) use renderer_pool::ThumbnailRendererPool;
use renderer_pool::{
    ThumbnailRendererLease, default_thumbnail_renderer_pool_size,
};

/// Lock a shared thumbnail mutex, recovering the guard if an earlier holder
/// panicked. The guarded state is bookkeeping only, so one poisoned lock must
/// not fail every other request in the folder.
fn lock_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
