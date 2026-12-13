use crate::error::RenderError;
use std::time::{Duration, Instant};

/// Absolute instant at which one offscreen render expires.
///
/// Carries the caller's own budget, so a thumbnail, preview or export deadline
/// never imposes itself on the other callers.
#[derive(Clone, Copy, Debug)]
pub struct RenderDeadline {
    deadline: Instant,
    requested_timeout: Duration,
    unbounded: bool,
}

impl RenderDeadline {
    /// Create a deadline relative to the current instant.
    /// An interval outside the platform clock's range expires immediately;
    /// the request stays bounded and returns its normal timeout error.
    #[must_use]
    pub fn after(timeout: Duration) -> Self {
        let now = Instant::now();
        Self {
            deadline: now.checked_add(timeout).unwrap_or(now),
            requested_timeout: timeout,
            unbounded: false,
        }
    }

    /// Wrap an existing absolute deadline. The requested timeout is zero, so a
    /// timeout error reports `Duration::ZERO`.
    #[must_use]
    pub const fn at(deadline: Instant) -> Self {
        Self {
            deadline,
            requested_timeout: Duration::ZERO,
            unbounded: false,
        }
    }

    /// Create an operation with no elapsed-time budget.
    ///
    /// A Preview Pane first frame is a synchronous COM contract: its caller
    /// must receive either the painted bitmap or the render error, never a
    /// timer-derived substitute.
    #[must_use]
    pub(crate) fn unbounded() -> Self {
        Self {
            deadline: Instant::now(),
            requested_timeout: Duration::ZERO,
            unbounded: true,
        }
    }

    /// Absolute instant at which this request expires. For an unbounded request
    /// it is the instant the deadline was created.
    #[must_use]
    pub const fn expires_at(self) -> Instant {
        self.deadline
    }

    /// Return the remaining budget, or a structured timeout once it expires.
    /// An unbounded deadline returns `Duration::MAX`.
    ///
    /// # Errors
    ///
    /// Returns [`RenderError::ReadbackTimeout`] when this request's absolute
    /// deadline has elapsed.
    pub fn remaining(self) -> Result<Duration, RenderError> {
        if self.unbounded {
            Ok(Duration::MAX)
        } else {
            // A deadline reached exactly has no budget left either; clocks
            // with a coarse tick report that instant as a zero remainder.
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
