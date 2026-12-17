use std::time::{Duration, Instant};

use crate::render_thumb::ThumbnailAttempt;

use super::super::test_support::run_thumbnail_job_within;
use super::*;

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

#[test]
fn an_unrepresentable_work_timeout_expires_without_panicking() {
    let gate = ThumbnailJobGate::new(1);
    let outcome: ThumbnailJobOutcome<()> = run_thumbnail_job_within(&gate, Duration::MAX, |_| {});
    assert!(matches!(outcome, ThumbnailJobOutcome::SetupTimedOut));
}
