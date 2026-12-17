//! The lifetime of one search: caller cancellation and the wall clock.

use std::time::{Duration, Instant};

use occluview_geometry::surface::{CancelFlag, GeometryControl, GeometryLimits};

use super::input::SearchSettings;
use super::result::Completion;

/// Resident bytes ceiling for one scan's exact surface; excess stops the index and clouds remain.
const SURFACE_MEMORY_BYTES: usize = 1 << 30;

/// Cancellation flag and wall clock that bound one alignment search.
#[derive(Clone, Debug)]
pub struct SearchControl {
    cancel: CancelFlag,
    started: Instant,
    wall_limit: Duration,
}

impl SearchControl {
    /// Start the clock with the given cancellation flag and wall limit.
    pub fn new(cancel: CancelFlag, wall_limit: Duration) -> Self {
        Self {
            cancel,
            started: Instant::now(),
            wall_limit,
        }
    }

    /// Request cancellation.
    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    /// Cancellation first, then `Deadline` once elapsed reaches the smaller wall limit;
    /// `None` continues.
    pub fn checkpoint(&self, caller_limit: Duration) -> Option<Completion> {
        if self.cancel.is_cancelled() {
            Some(Completion::Cancelled)
        } else if self.started.elapsed() >= self.wall_limit.min(caller_limit) {
            Some(Completion::Deadline)
        } else {
            None
        }
    }

    /// Time elapsed since the start.
    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    /// Geometry admission: shared cancel flag, the smaller wall limit, and only the memory ceiling.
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
mod tests;
