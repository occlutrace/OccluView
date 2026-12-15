//! The lifetime of one search: caller cancellation and the wall clock.

use std::time::{Duration, Instant};

use occluview_geometry::surface::{CancelFlag, GeometryControl, GeometryLimits};

use crate::{Completion, SearchSettings};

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

    /// Cancellation first, then `Deadline` when elapsed time reaches or exceeds the
    /// smaller of the two wall limits; `None` means continue.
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

    /// Geometry admission: shared cancel flag, the smaller of both wall limits, no work or
    /// input limits, and a `SURFACE_MEMORY_BYTES` memory ceiling.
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

    #[test]
    fn surface_admission_uses_the_lesser_wall_limit_and_the_memory_ceiling() {
        let control = SearchControl::new(CancelFlag::new(), Duration::from_secs(3));
        let short = SearchSettings {
            wall_limit: Duration::from_secs(2),
            ..SearchSettings::default()
        };
        let long = SearchSettings {
            wall_limit: Duration::from_secs(5),
            ..SearchSettings::default()
        };
        assert_eq!(
            control.surface_control(&short).wall_limit(),
            Duration::from_secs(2)
        );
        assert_eq!(
            control.surface_control(&long).wall_limit(),
            Duration::from_secs(3)
        );
        let limits = control.surface_control(&short).limits();
        assert_eq!(limits.memory_bytes, SURFACE_MEMORY_BYTES);
        assert_eq!(limits.query_calls, u64::MAX);
        assert_eq!(limits.triangle_tests, u64::MAX);
        assert_eq!(limits.single_query_tests, u64::MAX);
        assert_eq!(limits.operations, u64::MAX);
        assert_eq!(limits.point_pair_tests, u64::MAX);
        assert_eq!(limits.input_triangles, usize::MAX);
        assert_eq!(limits.input_vertices, usize::MAX);
    }
}
