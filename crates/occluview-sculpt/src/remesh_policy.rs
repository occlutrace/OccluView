//! Topology-edit policy: the density laws a remesh obeys, its budgets, and the
//! revision fence that tells a consumer the topology moved.
//!
//! These values are density laws and work budgets for one dab's topology work;
//! none depends on the operator. `TopologyRevision` is here because it
//! describes the mesh, not the session.

/// Fenced topology revision: one increment per topology-changing dab; undo
/// rewinds it to the journal's start. Consumers compare it against their base
/// revision, and a mismatch means the topology moved since that base.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct TopologyRevision(pub u32);

impl TopologyRevision {
    /// The next revision, wrapping rather than panicking at the limit.
    #[must_use]
    pub fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// One versioned policy for the whole dab: target spacing with hysteresis and
/// per-dab work budgets.
#[derive(Clone, Copy, Debug)]
pub struct RemeshPolicy {
    /// Target edge length as a fraction of dab radius.
    pub target_fraction_of_radius: f64,
    /// Split above this multiple of the target edge length.
    pub split_hysteresis: f64,
    /// Collapse below this multiple of the same target. A candidate also
    /// has to keep every surviving edge below the split threshold.
    pub collapse_hysteresis: f64,
    /// Candidate edges admitted per dab's topology work.
    pub max_candidates_per_dab: usize,
    /// Committed operations per dab; exhaustion skips topology work while
    /// ordinary Smooth continues.
    pub max_operations_per_dab: usize,
    /// Longest-edge split sweeps per densify call; each sweep splits the
    /// longest candidates still in the footprint.
    pub max_densify_sweeps: usize,
    /// Journal bytes admitted per dab.
    pub max_journal_bytes_per_dab: usize,
    /// Journal bytes admitted per stroke; the stroke keeps its Smooth
    /// deformation while topology work stands down past this.
    pub max_journal_bytes_per_stroke: usize,
    /// Net live groups one stroke may add; merges refund what splits spend.
    pub max_added_groups_per_stroke: usize,
    /// Net live groups one session may add.
    pub max_added_groups_per_session: usize,
    /// Optional cap on the target edge length, millimetres; `None` means
    /// uncapped.
    pub max_target_mm: Option<f64>,
}

impl RemeshPolicy {
    /// The standard live-remesh policy.
    pub fn standard() -> Self {
        Self {
            target_fraction_of_radius: 1.0 / 6.0,
            split_hysteresis: 4.0 / 3.0,
            collapse_hysteresis: 4.0 / 5.0,
            max_candidates_per_dab: 512,
            max_operations_per_dab: 48,
            max_densify_sweeps: 3,
            max_journal_bytes_per_dab: 256 * 1024,
            // 32 MiB: the stroke stands down its topology work before the
            // journal starts to dominate the undo budget.
            max_journal_bytes_per_stroke: 32 * 1024 * 1024,
            max_added_groups_per_stroke: 50_000,
            max_added_groups_per_session: 100_000,
            max_target_mm: None,
        }
    }

    /// Target edge length for a dab radius, capped by `max_target_mm`; `None`
    /// for a non-finite or non-positive radius. The session further caps it by
    /// the opening surface's spacing.
    pub fn target_for_radius(&self, radius: f64) -> Option<f64> {
        if radius.is_finite() && radius > 0.0 {
            let target = radius * self.target_fraction_of_radius;
            Some(match self.max_target_mm {
                Some(cap) if cap.is_finite() && cap > 0.0 => target.min(cap),
                _ => target,
            })
        } else {
            None
        }
    }

    /// Whether an edge of this length is over the split hysteresis.
    pub fn should_split(&self, length: f64, target: f64) -> bool {
        length.is_finite() && target > 0.0 && length > target * self.split_hysteresis
    }

    /// The lower edge of the shared split/collapse hysteresis band.
    pub fn collapse_threshold(&self, target: f64) -> f64 {
        target * self.collapse_hysteresis
    }

    /// Groups still admitted. Count live groups so retired slots do not consume
    /// the growth budget.
    pub fn remaining_group_growth(
        &self,
        groups: u32,
        stroke_base: u32,
        session_base: u32,
    ) -> usize {
        self.max_added_groups_per_stroke
            .saturating_sub(groups.saturating_sub(stroke_base) as usize)
            .min(
                self.max_added_groups_per_session
                    .saturating_sub(groups.saturating_sub(session_base) as usize),
            )
    }
}
