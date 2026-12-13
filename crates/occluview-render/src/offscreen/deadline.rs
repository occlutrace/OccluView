use crate::error::RenderError;
use std::time::{Duration, Instant};

/// Absolute instant at which one offscreen render expires.
#[derive(Clone, Copy, Debug)]
pub struct RenderDeadline {
    deadline: Instant,
    requested_timeout: Duration,
    unbounded: bool,
}

impl RenderDeadline {
    /// Create a deadline relative to now.
    /// An unrepresentable interval expires immediately with the normal timeout error.
    #[must_use]
    pub fn after(timeout: Duration) -> Self {
        let now = Instant::now();
        Self {
            deadline: now.checked_add(timeout).unwrap_or(now),
            requested_timeout: timeout,
            unbounded: false,
        }
    }

    /// Wrap an existing absolute deadline; timeout errors report `Duration::ZERO`.
    #[must_use]
    pub const fn at(deadline: Instant) -> Self {
        Self {
            deadline,
            requested_timeout: Duration::ZERO,
            unbounded: false,
        }
    }

    /// No elapsed-time budget; a Preview Pane first frame must return a real result.
    #[must_use]
    pub(crate) fn unbounded() -> Self {
        Self {
            deadline: Instant::now(),
            requested_timeout: Duration::ZERO,
            unbounded: true,
        }
    }

    /// Absolute expiry instant, or the creation instant when unbounded.
    #[must_use]
    pub const fn expires_at(self) -> Instant {
        self.deadline
    }

    /// Remaining budget, or `Duration::MAX` when unbounded.
    /// # Errors
    /// [`RenderError::ReadbackTimeout`] once the deadline has elapsed.
    pub fn remaining(self) -> Result<Duration, RenderError> {
        if self.unbounded {
            Ok(Duration::MAX)
        } else {
            // An exactly-reached deadline has no budget left either.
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
