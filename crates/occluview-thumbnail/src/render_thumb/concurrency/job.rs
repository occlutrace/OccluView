use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Instant;

#[cfg(test)]
use std::time::Duration;

use super::job_gate::{ThumbnailJobGate, ThumbnailJobPermit};

pub(in crate::render_thumb) enum ThumbnailJobProgress<T> {
    Prepared,
    Finished(T),
}

/// How a worker job ended relative to the caller's deadline.
pub(in crate::render_thumb) enum ThumbnailJobOutcome<T> {
    Finished(T),
    /// The deadline passed before a lane was acquired or before `Prepared`.
    SetupTimedOut,
    /// `Prepared` arrived but no verdict before the deadline.
    RenderTimedOut,
    Failed,
}

#[cfg(test)]
pub(super) fn run_thumbnail_job_within<T, F>(
    gate: &ThumbnailJobGate,
    timeout: Duration,
    work: F,
) -> ThumbnailJobOutcome<T>
where
    T: Send + 'static,
    F: FnOnce(mpsc::SyncSender<ThumbnailJobProgress<T>>) + Send + 'static,
{
    let deadline = Instant::now() + timeout;
    run_thumbnail_job_in_gate(gate, deadline, work)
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

fn run_thumbnail_job_in_gate<T, F>(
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

/// Run `work` with an already-acquired permit, so an earlier wait is not restarted.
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
            // The read cannot be cancelled, so the lane stays held until this thread exits.
            let _permit = permit;
            // A panic drops the sender, so the caller reports Failed.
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

/// A verdict received at or after `deadline` is a timeout.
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
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    use crate::render_thumb::ThumbnailAttempt;

    #[test]
    fn a_finished_message_received_at_the_deadline_is_not_a_bitmap() {
        let deadline = Instant::now() + Duration::from_secs(30);
        let value = ThumbnailAttempt::Bitmap(vec![1, 2, 3, 4]);

        let outcome = finished_message_outcome(deadline, deadline, false, value);
        assert!(matches!(outcome, ThumbnailJobOutcome::SetupTimedOut));
    }

    #[test]
    fn a_finished_message_after_preparation_is_a_render_timeout() {
        let deadline = Instant::now() + Duration::from_secs(30);
        let value = ThumbnailAttempt::Bitmap(vec![1, 2, 3, 4]);

        let outcome = finished_message_outcome(deadline, deadline, true, value);
        assert!(matches!(outcome, ThumbnailJobOutcome::RenderTimedOut));
    }
}
