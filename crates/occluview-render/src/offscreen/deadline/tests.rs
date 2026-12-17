#![allow(
    clippy::expect_used,
    reason = "deadline tests check timeout and error construction"
)]

use std::time::{Duration, Instant};

use crate::error::RenderError;

use super::*;

#[test]
fn unbounded_deadline_has_no_poll_timeout() {
    assert!(matches!(
        RenderDeadline::unbounded().poll_timeout(),
        Ok(None)
    ));
    assert_eq!(
        RenderDeadline::unbounded().remaining().ok(),
        Some(Duration::MAX)
    );
}

#[test]
fn unrepresentable_render_timeout_is_refused_without_panicking() {
    let deadline = RenderDeadline::after(Duration::MAX);
    assert!(matches!(
        deadline.remaining(),
        Err(RenderError::ReadbackTimeout { timeout }) if timeout == Duration::MAX
    ));
    assert!(deadline.poll_timeout().is_err());
}

#[test]
fn a_zero_timeout_reports_an_expired_deadline() {
    assert!(matches!(
        RenderDeadline::after(Duration::ZERO).remaining(),
        Err(RenderError::ReadbackTimeout { timeout }) if timeout.is_zero()
    ));
}

#[test]
fn caller_owned_deadline_expires_without_a_global_readback_budget() {
    let expired_at = Instant::now()
        .checked_sub(Duration::from_secs(1))
        .expect("one second before now is representable");
    let deadline = RenderDeadline::at(expired_at);

    assert!(matches!(
        deadline.remaining(),
        Err(RenderError::ReadbackTimeout {
            timeout: Duration::ZERO
        })
    ));
}
