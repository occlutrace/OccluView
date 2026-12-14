use std::collections::HashMap;
use std::panic::{self, AssertUnwindSafe};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Instant;

#[cfg(test)]
use std::time::Duration;

use super::lock_recover;
use super::super::{ThumbnailAttempt, ThumbnailRequestKey};

struct InflightThumbnail {
    state: Mutex<InflightThumbnailState>,
    ready: Condvar,
}

enum InflightThumbnailState {
    Running,
    Finished(InflightThumbnailResult),
}

/// Clonable leader verdict handed to coalesced followers.
#[derive(Clone)]
enum InflightThumbnailResult {
    Bitmap(Vec<u8>),
    TransientFailure,
}

impl From<ThumbnailAttempt> for InflightThumbnailResult {
    fn from(attempt: ThumbnailAttempt) -> Self {
        match attempt {
            ThumbnailAttempt::Bitmap(pixels) => Self::Bitmap(pixels),
            ThumbnailAttempt::TransientFailure => Self::TransientFailure,
        }
    }
}

impl From<InflightThumbnailResult> for ThumbnailAttempt {
    fn from(result: InflightThumbnailResult) -> Self {
        match result {
            InflightThumbnailResult::Bitmap(pixels) => Self::Bitmap(pixels),
            InflightThumbnailResult::TransientFailure => Self::TransientFailure,
        }
    }
}

enum InflightThumbnailLease {
    Leader(Arc<InflightThumbnail>),
    Follower(Arc<InflightThumbnail>),
}

static THUMBNAIL_INFLIGHT: OnceLock<
    Mutex<HashMap<ThumbnailRequestKey, Arc<InflightThumbnail>>>,
> = OnceLock::new();

fn thumbnail_inflight() -> &'static Mutex<HashMap<ThumbnailRequestKey, Arc<InflightThumbnail>>> {
    THUMBNAIL_INFLIGHT.get_or_init(|| Mutex::new(HashMap::new()))
}

impl InflightThumbnail {
    fn new() -> Self {
        Self {
            state: Mutex::new(InflightThumbnailState::Running),
            ready: Condvar::new(),
        }
    }
}

fn acquire_inflight_thumbnail(key: &ThumbnailRequestKey) -> InflightThumbnailLease {
    let mut inflight = lock_recover(thumbnail_inflight());
    if let Some(existing) = inflight.get(key) {
        return InflightThumbnailLease::Follower(existing.clone());
    }
    let entry = Arc::new(InflightThumbnail::new());
    inflight.insert(key.clone(), entry.clone());
    InflightThumbnailLease::Leader(entry)
}

fn finish_inflight_thumbnail(
    key: &ThumbnailRequestKey,
    entry: &Arc<InflightThumbnail>,
    result: InflightThumbnailResult,
) {
    {
        let mut state = lock_recover(&entry.state);
        *state = InflightThumbnailState::Finished(result);
        entry.ready.notify_all();
    }

    let mut inflight = lock_recover(thumbnail_inflight());
    if inflight
        .get(key)
        .is_some_and(|current| Arc::ptr_eq(current, entry))
    {
        inflight.remove(key);
    }
}

fn wait_for_inflight_thumbnail_by(
    entry: &Arc<InflightThumbnail>,
    deadline: Instant,
) -> Option<InflightThumbnailResult> {
    let mut state = lock_recover(&entry.state);

    loop {
        match &*state {
            InflightThumbnailState::Finished(result) => {
                let result = result.clone();
                return (Instant::now() < deadline).then_some(result);
            }
            InflightThumbnailState::Running => {
                let remaining = deadline.checked_duration_since(Instant::now())?;
                let (next_state, wait_result) = entry
                    .ready
                    .wait_timeout(state, remaining)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                state = next_state;
                if wait_result.timed_out() && matches!(&*state, InflightThumbnailState::Running) {
                    return None;
                }
            }
        }
    }
}

#[cfg(test)]
pub(in crate::render_thumb) fn render_coalesced_thumbnail(
    key: ThumbnailRequestKey,
    timeout: Duration,
    render: impl FnOnce() -> ThumbnailAttempt,
) -> ThumbnailAttempt {
    render_coalesced_thumbnail_by_inner(key, Instant::now() + timeout, render, || {})
}

#[cfg(test)]
pub(in crate::render_thumb) fn render_coalesced_thumbnail_with_follower_notice(
    key: ThumbnailRequestKey,
    timeout: Duration,
    render: impl FnOnce() -> ThumbnailAttempt,
    on_follower_wait: impl FnOnce(),
) -> ThumbnailAttempt {
    render_coalesced_thumbnail_by_inner(key, Instant::now() + timeout, render, on_follower_wait)
}

/// Run or join a coalesced render until a deadline fixed by the caller.
pub(in crate::render_thumb) fn render_coalesced_thumbnail_by(
    key: ThumbnailRequestKey,
    deadline: Instant,
    render: impl FnOnce() -> ThumbnailAttempt,
) -> ThumbnailAttempt {
    render_coalesced_thumbnail_by_inner(key, deadline, render, || {})
}

fn render_coalesced_thumbnail_by_inner(
    key: ThumbnailRequestKey,
    deadline: Instant,
    render: impl FnOnce() -> ThumbnailAttempt,
    on_follower_wait: impl FnOnce(),
) -> ThumbnailAttempt {
    // Followers inherit the leader's verdict; a timeout reports transient failure.
    match acquire_inflight_thumbnail(&key) {
        InflightThumbnailLease::Leader(entry) => {
            let attempt = panic::catch_unwind(AssertUnwindSafe(render)).unwrap_or_else(|_| {
                tracing::error!(
                    "thumbnail leader panicked outside the worker boundary; reporting transient failure"
                );
                ThumbnailAttempt::TransientFailure
            });
            let result = InflightThumbnailResult::from(attempt);
            finish_inflight_thumbnail(&key, &entry, result.clone());
            if Instant::now() < deadline {
                result.into()
            } else {
                ThumbnailAttempt::TransientFailure
            }
        }
        InflightThumbnailLease::Follower(entry) => {
            // Drop this call's producer closure, which owns its copy of the input, while waiting.
            drop(render);
            on_follower_wait();
            if let Some(result) = wait_for_inflight_thumbnail_by(&entry, deadline) {
                if Instant::now() < deadline {
                    result.into()
                } else {
                    ThumbnailAttempt::TransientFailure
                }
            } else {
                tracing::warn!(
                    ?deadline,
                    "waiting for an identical in-flight thumbnail timed out; reporting transient failure instead of duplicate render"
                );
                ThumbnailAttempt::TransientFailure
            }
        }
    }
}
