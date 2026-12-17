//! Cancellation, wall-clock and work ceilings, resident-byte admission, and the
//! build and query outcome types for geometry kernels.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Reason a geometry operation stopped before finishing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeometryStop {
    /// The caller cancelled the shared flag.
    Cancelled,
    /// The wall-clock budget elapsed.
    Deadline,
    /// A work ceiling or local allowance was exhausted.
    WorkLimit,
    /// A memory or input-size ceiling, or a failed allocation, rejected the work.
    ResourceLimit,
    /// A value was non-finite or not representable in the required type.
    Numerical,
}

impl GeometryStop {
    fn to_code(self) -> u8 {
        match self {
            GeometryStop::Cancelled => 1,
            GeometryStop::Deadline => 2,
            GeometryStop::WorkLimit => 3,
            GeometryStop::ResourceLimit => 4,
            GeometryStop::Numerical => 5,
        }
    }

    fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(GeometryStop::Cancelled),
            2 => Some(GeometryStop::Deadline),
            3 => Some(GeometryStop::WorkLimit),
            4 => Some(GeometryStop::ResourceLimit),
            5 => Some(GeometryStop::Numerical),
            _ => None,
        }
    }
}

/// Shared ceilings for a sequence of geometry operations.
#[derive(Clone, Copy, Debug)]
pub struct GeometryLimits {
    /// Maximum indexed queries charged over the control's lifetime.
    pub query_calls: u64,
    /// Maximum triangle distance tests shared across all queries.
    pub triangle_tests: u64,
    /// Maximum triangle distance tests allowed for one query.
    pub single_query_tests: u64,
    /// Maximum point-pair tests charged over the control's lifetime.
    pub point_pair_tests: u64,
    /// Maximum work units charged through `GeometryControl::charge_operations`.
    pub operations: u64,
    /// Resident allocation ceiling in bytes.
    pub memory_bytes: usize,
    /// Maximum input triangles accepted by one build.
    pub input_triangles: usize,
    /// Maximum input vertices accepted by one build.
    pub input_vertices: usize,
}

impl Default for GeometryLimits {
    fn default() -> Self {
        Self {
            query_calls: 8_000_000,
            triangle_tests: 80_000_000,
            single_query_tests: 16_384,
            point_pair_tests: 32_000_000,
            operations: 80_000_000,
            memory_bytes: 256 * 1024 * 1024,
            input_triangles: 2_000_000,
            input_vertices: 6_000_000,
        }
    }
}

/// Work totals, shared by every clone of a control.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GeometryCounters {
    /// Indexed queries started.
    pub query_calls: u64,
    /// Triangle distance tests performed.
    pub triangle_tests: u64,
    /// Point-pair tests charged.
    pub point_pair_tests: u64,
    /// Work units charged through `GeometryControl::charge_operations`.
    pub operations: u64,
    /// Resident bytes currently reserved.
    pub memory_bytes: u64,
    /// Highest value `memory_bytes` reached.
    pub peak_memory_bytes: u64,
}

#[derive(Debug)]
struct ControlState {
    cancel: CancelFlag,
    started: Instant,
    wall: Duration,
    limits: GeometryLimits,
    queries: AtomicU64,
    triangles: AtomicU64,
    operations: AtomicU64,
    point_pairs: AtomicU64,
    memory: AtomicU64,
    peak: AtomicU64,
    clock_ticks: AtomicU64,
    stopped: AtomicU8,
    #[cfg(test)]
    checkpoints: AtomicU64,
    #[cfg(test)]
    cancel_at_checkpoint: AtomicU64,
}

/// Cloneable admission handle: clones share counters, the recorded stop reason,
/// the cancel flag and local work allowances.
#[derive(Clone, Debug)]
pub struct GeometryControl(
    Arc<ControlState>,
    Option<Arc<PointPairAllowance>>,
    Option<Arc<OperationAllowance>>,
);

#[derive(Debug)]
struct OperationAllowance {
    ceiling: u64,
    stopped: AtomicBool,
}

#[derive(Debug)]
struct PointPairAllowance {
    limit: u64,
    used: AtomicU64,
    stopped: AtomicBool,
    parent: Option<Arc<PointPairAllowance>>,
}

impl GeometryControl {
    /// Create a control whose wall-clock budget starts now.
    pub fn new(cancel: CancelFlag, wall: Duration, limits: GeometryLimits) -> Self {
        Self::from_start(cancel, Instant::now(), wall, limits)
    }

    /// Adapt a caller's existing start instant so preprocessing counts toward its deadline.
    pub fn from_start(
        cancel: CancelFlag,
        started: Instant,
        wall: Duration,
        limits: GeometryLimits,
    ) -> Self {
        Self(
            Arc::new(ControlState {
                cancel,
                started,
                wall,
                limits,
                queries: AtomicU64::new(0),
                triangles: AtomicU64::new(0),
                operations: AtomicU64::new(0),
                point_pairs: AtomicU64::new(0),
                memory: AtomicU64::new(0),
                peak: AtomicU64::new(0),
                clock_ticks: AtomicU64::new(0),
                stopped: AtomicU8::new(0),
                #[cfg(test)]
                checkpoints: AtomicU64::new(0),
                #[cfg(test)]
                cancel_at_checkpoint: AtomicU64::new(0),
            }),
            None,
            None,
        )
    }

    /// Create a control with no work, memory, input or deadline limits.
    pub fn unlimited() -> Self {
        Self::cancellable(CancelFlag::new())
    }

    /// Create a control bounded only by the given cancel flag.
    pub fn cancellable(cancel: CancelFlag) -> Self {
        Self::new(
            cancel,
            Duration::MAX,
            GeometryLimits {
                query_calls: u64::MAX,
                triangle_tests: u64::MAX,
                single_query_tests: u64::MAX,
                operations: u64::MAX,
                point_pair_tests: u64::MAX,
                memory_bytes: usize::MAX,
                input_triangles: usize::MAX,
                input_vertices: usize::MAX,
            },
        )
    }

    /// Return the configured ceilings.
    pub fn limits(&self) -> GeometryLimits {
        self.0.limits
    }

    /// Return the wall-clock budget.
    pub fn wall_limit(&self) -> Duration {
        self.0.wall
    }

    /// Return the first applicable stop: cancellation, deadline, a recorded stop,
    /// or a spent local allowance.
    pub fn checkpoint(&self) -> Option<GeometryStop> {
        #[cfg(test)]
        self.note_checkpoint();
        if self.0.cancel.is_cancelled() {
            return Some(GeometryStop::Cancelled);
        }
        if self.0.started.elapsed() >= self.0.wall {
            return Some(GeometryStop::Deadline);
        }
        self.recorded_stop().or_else(|| self.local_stop())
    }

    /// Return the counters; each field is loaded separately, so the values need not
    /// come from one instant.
    pub fn counters(&self) -> GeometryCounters {
        GeometryCounters {
            query_calls: self.0.queries.load(Ordering::Relaxed),
            triangle_tests: self.0.triangles.load(Ordering::Relaxed),
            operations: self.0.operations.load(Ordering::Relaxed),
            point_pair_tests: self.0.point_pairs.load(Ordering::Relaxed),
            memory_bytes: self.0.memory.load(Ordering::Relaxed),
            peak_memory_bytes: self.0.peak.load(Ordering::Relaxed),
        }
    }

    /// Charge work before doing it. The clock is sampled on the first charge, on any
    /// charge of at least 128 operations, and when a charge reaches or crosses a 128-tick multiple.
    ///
    /// # Errors
    /// Cancelled, past the deadline, a recorded stop, or a work ceiling or allowance is exhausted.
    pub fn charge_operations(&self, count: u64) -> Result<(), GeometryStop> {
        self.charge(ChargeRequest {
            counter: &self.0.operations,
            limit: self.0.limits.operations,
            count,
            allowance: self.2.as_deref(),
            ignore_point_spent: false,
        })
    }

    /// Allow `count` more operations, counted from the shared total at creation, capped by
    /// ceilings and enclosing allowances; shared work consumes it, exhaustion stops only sharers.
    #[must_use]
    pub fn with_operation_allowance(&self, count: u64) -> Self {
        let ceiling = self
            .0
            .operations
            .load(Ordering::Relaxed)
            .saturating_add(count)
            .min(self.0.limits.operations)
            .min(self.2.as_ref().map_or(u64::MAX, |local| local.ceiling));
        Self(
            self.0.clone(),
            self.1.clone(),
            Some(Arc::new(OperationAllowance {
                ceiling,
                stopped: AtomicBool::new(false),
            })),
        )
    }

    /// Allow at most `count` point-pair tests for this control's clones, clamped to any
    /// enclosing allowance; charges count against every enclosing allowance and the shared total.
    #[must_use]
    pub fn with_point_pair_allowance(&self, count: u64) -> Self {
        let count = self.1.as_ref().map_or(count, |local| {
            count.min(
                local
                    .limit
                    .saturating_sub(local.used.load(Ordering::Relaxed)),
            )
        });
        Self(
            self.0.clone(),
            Some(Arc::new(PointPairAllowance {
                limit: count,
                used: AtomicU64::new(0),
                stopped: AtomicBool::new(false),
                parent: self.1.clone(),
            })),
            self.2.clone(),
        )
    }

    /// Charge `count` point-pair tests against every enclosing allowance and the shared
    /// total, innermost first; a refused charge returns `WorkLimit`.
    ///
    /// # Errors
    /// Cancelled, past the deadline, a recorded stop, or a work ceiling or allowance is exhausted.
    pub fn charge_point_pairs(&self, count: u64) -> Result<(), GeometryStop> {
        if let Some(stop) = self.checkpoint() {
            return Err(stop);
        }
        let mut allowance = self.1.as_ref();
        while let Some(local) = allowance {
            if local
                .used
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |old| {
                    old.checked_add(count).filter(|&next| next <= local.limit)
                })
                .is_err()
            {
                local.stopped.store(true, Ordering::Relaxed);
                // Undo this call's charges on inner allowances before returning.
                let mut charged = self.1.as_ref();
                while let Some(done) = charged {
                    if std::ptr::eq(done, local) {
                        break;
                    }
                    done.used.fetch_sub(count, Ordering::Relaxed);
                    charged = done.parent.as_ref();
                }
                return Err(GeometryStop::WorkLimit);
            }
            allowance = local.parent.as_ref();
        }
        match self.charge(ChargeRequest {
            counter: &self.0.point_pairs,
            limit: self.0.limits.point_pair_tests,
            count,
            allowance: None,
            ignore_point_spent: true,
        }) {
            Ok(()) => Ok(()),
            Err(stop) => {
                let mut charged = self.1.as_ref();
                while let Some(done) = charged {
                    done.used.fetch_sub(count, Ordering::Relaxed);
                    charged = done.parent.as_ref();
                }
                Err(stop)
            }
        }
    }

    pub(super) fn begin_query(&self) -> Result<(), GeometryStop> {
        self.charge(ChargeRequest {
            counter: &self.0.queries,
            limit: self.0.limits.query_calls,
            count: 1,
            allowance: None,
            ignore_point_spent: false,
        })
    }

    pub(super) fn triangle_test(&self, local: &mut u64) -> Result<(), GeometryStop> {
        if *local >= self.0.limits.single_query_tests {
            // Per-call ceiling, not a shared stop: that would fail every later query.
            return Err(GeometryStop::WorkLimit);
        }
        self.charge(ChargeRequest {
            counter: &self.0.triangles,
            limit: self.0.limits.triangle_tests,
            count: 1,
            allowance: None,
            ignore_point_spent: false,
        })?;
        *local += 1;
        Ok(())
    }

    fn charge(&self, request: ChargeRequest<'_>) -> Result<(), GeometryStop> {
        let ChargeRequest {
            counter,
            limit,
            count,
            allowance,
            ignore_point_spent,
        } = request;
        #[cfg(test)]
        self.note_checkpoint();
        if self.0.cancel.is_cancelled() {
            return Err(GeometryStop::Cancelled);
        }
        if let Some(stop) = self
            .recorded_stop()
            .or_else(|| self.local_stop_for_charge(ignore_point_spent))
        {
            return Err(stop);
        }
        let ticks = self.0.clock_ticks.fetch_add(count, Ordering::Relaxed);
        if (ticks == 0 || count >= 128 || ticks % 128 >= 128 - count)
            && self.0.started.elapsed() >= self.0.wall
        {
            return Err(GeometryStop::Deadline);
        }
        let ceiling = allowance.map_or(limit, |local| limit.min(local.ceiling));
        match counter.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |old| {
            old.checked_add(count).filter(|&next| next <= ceiling)
        }) {
            Ok(_) => Ok(()),
            Err(old) => match allowance {
                Some(local)
                    if old
                        .checked_add(count)
                        .is_none_or(|next| next > local.ceiling) =>
                {
                    if let Some(stop) = self.checkpoint() {
                        return Err(stop);
                    }
                    local.stopped.store(true, Ordering::Relaxed);
                    Err(GeometryStop::WorkLimit)
                }
                _ => Err(self.record_stop(GeometryStop::WorkLimit)),
            },
        }
    }

    /// Record the first shared stop reason. A local allowance failure is returned
    /// unrecorded so it stops only the clones that share that allowance.
    pub(super) fn stop(&self, reason: GeometryStop) -> GeometryStop {
        if reason == GeometryStop::WorkLimit && self.local_stop().is_some() {
            return reason;
        }
        self.record_stop(reason)
    }

    fn record_stop(&self, reason: GeometryStop) -> GeometryStop {
        let encoded = reason.to_code();
        // First recorded reason wins; the caller reads the stored code below, so
        // either outcome of this relaxed race is acceptable.
        let _race_outcome =
            self.0
                .stopped
                .compare_exchange(0, encoded, Ordering::Relaxed, Ordering::Relaxed);
        self.recorded_stop().unwrap_or(reason)
    }

    /// Count a control checkpoint and apply a test cancellation target when it is reached.
    #[cfg(test)]
    fn note_checkpoint(&self) {
        let visit = self
            .0
            .checkpoints
            .fetch_add(1, Ordering::Relaxed)
            .saturating_add(1);
        let target = self.0.cancel_at_checkpoint.load(Ordering::Relaxed);
        if target != 0 && visit >= target {
            self.0.cancel.cancel();
        }
    }

    /// Cancel this control at the `target`-th checkpoint for deterministic tests.
    #[cfg(test)]
    pub(crate) fn test_cancel_at_checkpoint(&self, target: u64) {
        assert!(target > 0, "checkpoint target must be positive");
        self.0.cancel_at_checkpoint.store(target, Ordering::Relaxed);
    }

    /// Number of checkpoints visited by this control in test builds.
    #[cfg(test)]
    pub(crate) fn test_checkpoint_count(&self) -> u64 {
        self.0.checkpoints.load(Ordering::Relaxed)
    }

    fn recorded_stop(&self) -> Option<GeometryStop> {
        GeometryStop::from_code(self.0.stopped.load(Ordering::Relaxed))
    }

    fn local_stop(&self) -> Option<GeometryStop> {
        self.local_stop_for_charge(false)
    }

    fn local_stop_for_charge(&self, ignore_point_spent: bool) -> Option<GeometryStop> {
        let point_pairs = self.1.as_ref().is_some_and(|local| {
            local.stopped.load(Ordering::Relaxed)
                || (!ignore_point_spent && local.used.load(Ordering::Relaxed) >= local.limit)
        });
        let operations = self.2.as_ref().is_some_and(|local| {
            local.stopped.load(Ordering::Relaxed)
                || self.0.operations.load(Ordering::Relaxed) >= local.ceiling
        });
        (point_pairs || operations).then_some(GeometryStop::WorkLimit)
    }

    /// Reserve resident bytes until the returned guard drops.
    ///
    /// # Errors
    /// Cancelled, past the deadline, a stop is already recorded, a work allowance is spent,
    /// or the memory ceiling rejects the bytes.
    pub fn reserve(&self, bytes: usize) -> Result<GeometryMemory, GeometryStop> {
        if let Some(stop) = self.checkpoint() {
            return Err(stop);
        }
        let bytes = u64::try_from(bytes).map_err(|_| self.stop(GeometryStop::ResourceLimit))?;
        let limit = u64::try_from(self.0.limits.memory_bytes).unwrap_or(u64::MAX);
        let old = self
            .0
            .memory
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |old| {
                old.checked_add(bytes).filter(|&next| next <= limit)
            })
            .map_err(|_| self.stop(GeometryStop::ResourceLimit))?;
        self.0.peak.fetch_max(old + bytes, Ordering::Relaxed);
        Ok(GeometryMemory {
            control: self.clone(),
            bytes,
        })
    }
}

/// Reservation of resident bytes that releases them when dropped.
#[derive(Debug)]
pub struct GeometryMemory {
    control: GeometryControl,
    bytes: u64,
}

impl GeometryMemory {
    /// Return the bytes currently reserved by this guard.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    pub(super) fn shrink_to(&mut self, bytes: usize) {
        let next = u64::try_from(bytes).unwrap_or(u64::MAX).min(self.bytes);
        self.control
            .0
            .memory
            .fetch_sub(self.bytes - next, Ordering::Relaxed);
        self.bytes = next;
    }
}

impl Drop for GeometryMemory {
    fn drop(&mut self) {
        self.control
            .0
            .memory
            .fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

/// Empty vector with `capacity` reserved; this does not charge resident bytes.
/// An allocation failure records and returns `ResourceLimit`, or returns the stop already recorded.
pub(super) fn allocated_vec<T>(
    capacity: usize,
    control: &GeometryControl,
) -> Result<Vec<T>, GeometryStop> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(capacity)
        .map_err(|_| control.stop(GeometryStop::ResourceLimit))?;
    Ok(values)
}

struct ChargeRequest<'a> {
    counter: &'a AtomicU64,
    limit: u64,
    count: u64,
    allowance: Option<&'a OperationAllowance>,
    ignore_point_spent: bool,
}

/// Result of building a surface index.
#[derive(Debug)]
pub enum BuildOutcome<T> {
    /// Index built with no interruption.
    Complete(T),
    /// Build stopped before finishing; no index is returned.
    Partial {
        /// Stop that ended the build.
        reason: GeometryStop,
    },
    /// No kept facet survived preprocessing, so no index was built.
    Empty,
}

/// Result of a nearest-point query.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum QueryOutcome<T> {
    /// Exact result, or `None` when no point is in reach or the query was invalid.
    Complete(Option<T>),
    /// Search ended early. The hit is the best found, so its distance bounds the
    /// nearest distance from above.
    Interrupted {
        /// Closest hit found before the stop.
        best: Option<T>,
        /// Stop that ended the search.
        reason: GeometryStop,
    },
}

/// Cooperative cancellation flag whose clones share one bit.
#[derive(Clone, Debug, Default)]
pub struct CancelFlag(Arc<AtomicBool>);

impl CancelFlag {
    /// Create an uncancelled flag.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Mark the flag and every clone as cancelled.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// Return whether cancellation was requested.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::{CancelFlag, GeometryControl, GeometryLimits, GeometryStop};

    #[test]
    fn local_operation_exhaustion_preserves_remaining_global_work() {
        let parent = GeometryControl::new(
            CancelFlag::new(),
            std::time::Duration::from_secs(10),
            GeometryLimits {
                operations: 10,
                ..GeometryLimits::default()
            },
        );
        let local = parent.with_operation_allowance(2);
        let nested = local.with_point_pair_allowance(1);
        assert!(nested.charge_operations(2).is_ok());
        assert_eq!(local.checkpoint(), Some(GeometryStop::WorkLimit));
        assert_eq!(nested.charge_operations(1), Err(GeometryStop::WorkLimit));
        assert_eq!(local.checkpoint(), Some(GeometryStop::WorkLimit));
        assert_eq!(nested.begin_query(), Err(GeometryStop::WorkLimit));
        assert_eq!(
            nested.stop(GeometryStop::WorkLimit),
            GeometryStop::WorkLimit
        );
        assert_eq!(parent.checkpoint(), None);
        assert!(parent.charge_operations(8).is_ok());
        assert_eq!(parent.counters().operations, 10);
        assert_eq!(parent.charge_operations(1), Err(GeometryStop::WorkLimit));
    }

    #[test]
    fn local_point_pair_exhaustion_preserves_global_work() {
        let parent = GeometryControl::new(
            CancelFlag::new(),
            std::time::Duration::from_secs(10),
            GeometryLimits::default(),
        );
        let local = parent.with_point_pair_allowance(2);
        assert!(local.charge_point_pairs(2).is_ok());
        assert_eq!(local.checkpoint(), Some(GeometryStop::WorkLimit));
        assert_eq!(local.charge_point_pairs(1), Err(GeometryStop::WorkLimit));
        assert_eq!(local.checkpoint(), Some(GeometryStop::WorkLimit));
        assert_eq!(parent.checkpoint(), None);
        assert!(parent.charge_point_pairs(1).is_ok());
        assert_eq!(parent.counters().point_pair_tests, 3);
        parent.0.cancel.cancel();
        assert_eq!(local.checkpoint(), Some(GeometryStop::Cancelled));
    }

    #[test]
    fn nested_point_pair_allowance_counts_against_the_parent_budget() {
        let parent = GeometryControl::unlimited();
        let outer = parent.with_point_pair_allowance(2);
        let inner = outer.with_point_pair_allowance(2);
        assert!(inner.charge_point_pairs(2).is_ok());
        assert_eq!(outer.charge_point_pairs(1), Err(GeometryStop::WorkLimit));
        assert_eq!(parent.counters().point_pair_tests, 2);
    }

    #[test]
    fn nested_operation_allowance_is_capped_by_the_enclosing_allowance() {
        let parent = GeometryControl::unlimited();
        let outer = parent.with_operation_allowance(5);
        let inner = outer.with_operation_allowance(10);
        assert!(inner.charge_operations(5).is_ok());
        assert_eq!(inner.charge_operations(1), Err(GeometryStop::WorkLimit));
        assert_eq!(parent.counters().operations, 5);
        assert_eq!(parent.checkpoint(), None);
        assert!(parent.charge_operations(1).is_ok());
    }

    #[test]
    fn parallel_operation_charges_stay_within_the_shared_allowance() {
        for _ in 0..32 {
            let parent = GeometryControl::unlimited();
            let local = parent.with_operation_allowance(10_000);
            let barrier = std::sync::Barrier::new(8);
            std::thread::scope(|scope| {
                for _ in 0..8 {
                    scope.spawn(|| {
                        barrier.wait();
                        let _ignored = local.clone().charge_operations(10_000);
                    });
                }
            });
            assert!(parent.counters().operations <= 10_000);
        }
    }

    #[test]
    fn refused_point_pair_charge_restores_inner_allowances() {
        let parent = GeometryControl::unlimited();
        let outer = parent.with_point_pair_allowance(5);
        let inner = outer.with_point_pair_allowance(5);
        assert!(outer.charge_point_pairs(1).is_ok());
        assert_eq!(inner.charge_point_pairs(5), Err(GeometryStop::WorkLimit));
        assert!(inner.charge_point_pairs(1).is_ok());
        assert_eq!(parent.counters().point_pair_tests, 2);
    }

    #[test]
    fn cloned_flags_share_cancellation() {
        let flag = CancelFlag::new();
        let echo = flag.clone();
        assert!(!flag.is_cancelled());
        echo.cancel();
        assert!(flag.is_cancelled(), "cancellation reaches every clone");
    }

    #[test]
    fn zero_allowances_are_spent_from_the_start() {
        let parent = GeometryControl::unlimited();
        assert_eq!(
            parent.with_operation_allowance(0).checkpoint(),
            Some(GeometryStop::WorkLimit)
        );
        assert_eq!(
            parent.with_point_pair_allowance(0).checkpoint(),
            Some(GeometryStop::WorkLimit)
        );
        assert_eq!(parent.checkpoint(), None);
    }

    #[test]
    fn global_point_pair_limit_records_the_stop_after_a_local_allowance_is_spent() {
        let parent = GeometryControl::new(
            CancelFlag::new(),
            std::time::Duration::from_secs(10),
            GeometryLimits {
                point_pair_tests: 5,
                ..GeometryLimits::default()
            },
        );
        let local = parent.with_point_pair_allowance(6);
        assert_eq!(local.charge_point_pairs(6), Err(GeometryStop::WorkLimit));
        assert_eq!(parent.checkpoint(), Some(GeometryStop::WorkLimit));
        assert_eq!(local.charge_point_pairs(1), Err(GeometryStop::WorkLimit));
        assert_eq!(parent.counters().point_pair_tests, 0);
    }
}
