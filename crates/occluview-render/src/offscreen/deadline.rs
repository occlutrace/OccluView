//! Render deadline budgets and remaining-time checks.

use std::time::{Duration, Instant};

use crate::error::RenderError;

/// Time budget for one offscreen render and its readback.
#[derive(Clone, Copy, Debug)]
pub struct RenderDeadline {
    deadline: Instant,
    requested_timeout: Duration,
    unbounded: bool,
}

impl RenderDeadline {
    /// Deadline `timeout` from now; a zero or unrepresentable interval expires immediately.
    #[must_use]
    pub fn after(timeout: Duration) -> Self {
        let now = Instant::now();
        Self {
            deadline: now.checked_add(timeout).unwrap_or(now),
            requested_timeout: timeout,
            unbounded: false,
        }
    }

    /// Fixed deadline instant with no requested timeout recorded.
    #[must_use]
    pub const fn at(deadline: Instant) -> Self {
        Self {
            deadline,
            requested_timeout: Duration::ZERO,
            unbounded: false,
        }
    }

    #[must_use]
    pub(crate) fn unbounded() -> Self {
        Self {
            deadline: Instant::now(),
            requested_timeout: Duration::ZERO,
            unbounded: true,
        }
    }

    /// Remaining budget; unbounded deadlines return `Duration::MAX`.
    ///
    /// # Errors
    /// Returns `ReadbackTimeout` when no time is left, including a zero remainder.
    pub fn remaining(self) -> Result<Duration, RenderError> {
        if self.unbounded {
            Ok(Duration::MAX)
        } else {
            self.deadline
                .checked_duration_since(Instant::now())
                .filter(|left| !left.is_zero())
                .ok_or_else(|| self.timeout_error())
        }
    }

    pub(crate) fn poll_timeout(self) -> Result<Option<Duration>, RenderError> {
        if self.unbounded {
            Ok(None)
        } else {
            self.remaining().map(Some)
        }
    }

    pub(crate) fn timeout_error(self) -> RenderError {
        RenderError::ReadbackTimeout {
            timeout: self.requested_timeout,
        }
    }
}

#[cfg(test)]
mod tests {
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
}
