//! The lifetime of one search: caller cancellation and the wall clock.

use std::time::{Duration, Instant};

use occluview_geometry::surface::{CancelFlag, GeometryControl, GeometryLimits};

use crate::{Completion, SearchSettings};

/// Resident-memory ceiling of one scan's exact surface; larger scans are sampled.
const SURFACE_MEMORY_BYTES: usize = 1 << 30;

/// Cancellation flag and wall clock that bound one alignment search.
#[derive(Clone, Debug)]
pub struct SearchControl {
    cancel: CancelFlag,
    started: Instant,
    wall_limit: Duration,
}

impl SearchControl {
    /// Start the clock with the given cancellation flag and maximum wall time.
    pub fn new(cancel: CancelFlag, wall_limit: Duration) -> Self {
        Self {
            cancel,
            started: Instant::now(),
            wall_limit,
        }
    }

    /// Request cancellation; poses already found remain reviewable.
    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    /// Cancellation first, then the lesser of the two wall allowances; a limit
    /// stops the search once the elapsed time reaches it. `None` means the
    /// search may continue.
    pub fn checkpoint(&self, caller_limit: Duration) -> Option<Completion> {
        if self.cancel.is_cancelled() {
            Some(Completion::Cancelled)
        } else if self.started.elapsed() >= self.wall_limit.min(caller_limit) {
            Some(Completion::Deadline)
        } else {
            None
        }
    }

    /// Time elapsed since the search started.
    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    /// Geometry admission for one scan's index: no work or input-size ceilings
    /// (the search enforces its own input limits), the shared deadline, and
    /// `SURFACE_MEMORY_BYTES` of resident memory.
    pub(crate) fn surface_control(&self, settings: &SearchSettings) -> GeometryControl {
        GeometryControl::from_start(
            self.cancel.clone(),
            self.started,
            self.wall_limit.min(settings.wall_limit),
            GeometryLimits {
                query_calls: u64::MAX,
                triangle_tests: u64::MAX,
                single_query_tests: u64::MAX,
                operations: u64::MAX,
                point_pair_tests: u64::MAX,
                memory_bytes: SURFACE_MEMORY_BYTES,
                input_triangles: usize::MAX,
                input_vertices: usize::MAX,
            },
        )
    }
}

impl Default for SearchControl {
    fn default() -> Self {
        Self::new(CancelFlag::new(), Duration::from_secs(10))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellation_is_reported_before_the_deadline() {
        let control = SearchControl::new(CancelFlag::new(), Duration::ZERO);
        assert_eq!(
            control.checkpoint(Duration::MAX),
            Some(Completion::Deadline)
        );
        control.cancel();
        assert_eq!(
            control.checkpoint(Duration::MAX),
            Some(Completion::Cancelled)
        );
    }

    #[test]
    fn the_lesser_allowance_decides() {
        let control = SearchControl::new(CancelFlag::new(), Duration::MAX);
        assert_eq!(control.checkpoint(Duration::MAX), None);
        assert_eq!(
            control.checkpoint(Duration::ZERO),
            Some(Completion::Deadline)
        );
    }
}
