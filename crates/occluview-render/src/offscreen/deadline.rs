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
mod tests;
