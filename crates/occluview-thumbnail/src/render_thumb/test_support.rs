//! Test-only signal for the file pixel cache.

use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

static THUMBNAIL_FILE_CACHE_CHANGED: OnceLock<(Mutex<()>, Condvar)> = OnceLock::new();

fn thumbnail_file_cache_changed() -> &'static (Mutex<()>, Condvar) {
    THUMBNAIL_FILE_CACHE_CHANGED.get_or_init(|| (Mutex::new(()), Condvar::new()))
}

pub(in crate::render_thumb) fn notify_thumbnail_file_cache_changed() {
    let (lock, changed) = thumbnail_file_cache_changed();
    let _guard = lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    changed.notify_all();
}

/// Wait until `cached` reports true, re-checking it with the notification lock held so an
/// insert between the check and the wait is not missed; returns false when `timeout` expires.
pub(in crate::render_thumb) fn wait_for_thumbnail_file_cache(
    timeout: Duration,
    mut cached: impl FnMut() -> bool,
) -> bool {
    let deadline = Instant::now() + timeout;
    let (lock, changed) = thumbnail_file_cache_changed();
    let mut guard = lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    loop {
        if cached() {
            return true;
        }
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            return false;
        };
        let (next_guard, result) = changed
            .wait_timeout(guard, remaining)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard = next_guard;
        if result.timed_out() && !cached() {
            return false;
        }
    }
}
