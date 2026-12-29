//! Worker-thread thumbnail job execution, permits, timeouts, and panic recovery.

use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Instant;

use super::job_gate::{ThumbnailJobGate, ThumbnailJobPermit};

pub(in crate::render_thumb) enum ThumbnailJobProgress<T> {
    Prepared,
    Finished(T),
}

/// Sends a job's `Finished` verdict; a missing receiver is ignored.
pub(in crate::render_thumb) fn send_thumbnail_job_finished<T>(
    progress: &mpsc::SyncSender<ThumbnailJobProgress<T>>,
    value: T,
) {
    // Receiver gone after a timeout, the finish notification is best-effort.
    drop(progress.send(ThumbnailJobProgress::Finished(value)));
}

pub(in crate::render_thumb) enum ThumbnailJobOutcome<T> {
    Finished(T),
    /// No `Prepared` before the deadline.
    SetupTimedOut,
    /// `Prepared` arrived but no verdict before the deadline.
    RenderTimedOut,
    Failed,
}

pub(in crate::render_thumb) fn run_thumbnail_job_by_deadline<T, F>(
    deadline: Instant,
    work: F,
) -> ThumbnailJobOutcome<T>
where
    T: Send + 'static,
    F: FnOnce(mpsc::SyncSender<ThumbnailJobProgress<T>>) + Send + 'static,
{
    run_thumbnail_job_in_gate(ThumbnailJobGate::shared(), deadline, work)
}

pub(super) fn run_thumbnail_job_in_gate<T, F>(
    gate: &ThumbnailJobGate,
    deadline: Instant,
    work: F,
) -> ThumbnailJobOutcome<T>
where
    T: Send + 'static,
    F: FnOnce(mpsc::SyncSender<ThumbnailJobProgress<T>>) + Send + 'static,
{
    let Some(permit) = gate.acquire_by(deadline) else {
        return ThumbnailJobOutcome::SetupTimedOut;
    };
    run_thumbnail_job_with_permit(permit, deadline, work)
}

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
            let _permit = permit;
            // Worker panic is caught, the dropped sender reports failure to the receiver.
            drop(panic::catch_unwind(AssertUnwindSafe(|| work(tx))));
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
            return timeout_outcome(prepared);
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
                return timeout_outcome(prepared);
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return ThumbnailJobOutcome::Failed,
        }
    }
}

fn timeout_outcome<T>(prepared: bool) -> ThumbnailJobOutcome<T> {
    if prepared {
        ThumbnailJobOutcome::RenderTimedOut
    } else {
        ThumbnailJobOutcome::SetupTimedOut
    }
}

fn finished_message_outcome<T>(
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

#[cfg(test)]
mod tests;
