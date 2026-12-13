use super::job_gate::{ThumbnailJobGate, ThumbnailJobPermit};
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Instant;

#[cfg(test)]
use std::time::Duration;

pub(in crate::render_thumb) enum ThumbnailJobProgress<T> {
    Prepared,
    Finished(T),
}

pub(in crate::render_thumb) enum ThumbnailJobOutcome<T> {
    Finished(T),
    SetupTimedOut,
    RenderTimedOut,
    Failed,
}

/// Run `work` under one deadline fixed at entry, so waiting for setup and
/// rendering share a single request budget.
#[cfg(test)]
pub(super) fn run_thumbnail_job_within<T, F>(
    timeout: Duration,
    work: F,
) -> ThumbnailJobOutcome<T>
where
    T: Send + 'static,
    F: FnOnce(mpsc::SyncSender<ThumbnailJobProgress<T>>) + Send + 'static,
{
    // One budget covers slot wait and render together, so a request cannot
    // spend twice the caller's timeout.
    let deadline = Instant::now() + timeout;
    run_thumbnail_job_by_deadline(deadline, work)
}

/// Start a thumbnail worker under an absolute deadline fixed at request entry.
pub(in crate::render_thumb) fn run_thumbnail_job_by_deadline<T, F>(
    deadline: Instant,
    work: F,
) -> ThumbnailJobOutcome<T>
where
    T: Send + 'static,
    F: FnOnce(mpsc::SyncSender<ThumbnailJobProgress<T>>) + Send + 'static,
{
    let Some(permit) = ThumbnailJobGate::shared().acquire_by(deadline) else {
        return ThumbnailJobOutcome::SetupTimedOut;
    };
    run_thumbnail_job_with_permit(permit, deadline, work)
}

/// Run `work` on a worker thread against the caller's deadline and permit, so a
/// wait that already happened is spent rather than started again. The shell
/// reserves the permit before copying an `IStream`, so copy and render spend
/// one request budget; tests use a private gate to stay local.
pub(in crate::render_thumb) fn run_thumbnail_job_with_permit<T, F>(
    permit: ThumbnailJobPermit,
    deadline: Instant,
    work: F,
) -> ThumbnailJobOutcome<T>
where
    T: Send + 'static,
    F: FnOnce(mpsc::SyncSender<ThumbnailJobProgress<T>>) + Send + 'static,
{
    let (tx, rx) = mpsc::sync_channel(2);
    let timed_out = Arc::new(AtomicBool::new(false));
    let timed_out_worker = timed_out.clone();
    let spawn = std::thread::Builder::new()
        .name("occluview-thumbnail-job".to_string())
        .spawn(move || {
            // Keep the permit with the worker after the caller times out. The
            // decode/readback cannot be cancelled safely, and releasing the
            // slot early would let a large folder create unbounded survivors.
            let _permit = permit;
            let _ = panic::catch_unwind(AssertUnwindSafe(|| work(tx)));
            if timed_out_worker.load(Ordering::Relaxed) {
                tracing::debug!(
                    "thumbnail worker completed after caller timed out; releasing its burst slot"
                );
            }
        });
    if spawn.is_err() {
        return ThumbnailJobOutcome::Failed;
    }

    let mut prepared = false;
    loop {
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            timed_out.store(true, Ordering::Relaxed);
            return if prepared {
                ThumbnailJobOutcome::RenderTimedOut
            } else {
                ThumbnailJobOutcome::SetupTimedOut
            };
        };
        match rx.recv_timeout(remaining) {
            Ok(ThumbnailJobProgress::Prepared) => prepared = true,
            Ok(ThumbnailJobProgress::Finished(value)) => {
                let outcome = finished_message_outcome(deadline, Instant::now(), prepared, value);
                if !matches!(&outcome, ThumbnailJobOutcome::Finished(_)) {
                    timed_out.store(true, Ordering::Relaxed);
                }
                return outcome;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                timed_out.store(true, Ordering::Relaxed);
                return if prepared {
                    ThumbnailJobOutcome::RenderTimedOut
                } else {
                    ThumbnailJobOutcome::SetupTimedOut
                };
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return ThumbnailJobOutcome::Failed,
        }
    }
}

pub(super) fn finished_message_outcome<T>(
    deadline: Instant,
    received_at: Instant,
    prepared: bool,
    value: T,
) -> ThumbnailJobOutcome<T> {
    if received_at < deadline {
        ThumbnailJobOutcome::Finished(value)
    } else if prepared {
        ThumbnailJobOutcome::RenderTimedOut
    } else {
        ThumbnailJobOutcome::SetupTimedOut
    }
}
