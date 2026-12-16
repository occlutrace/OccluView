//! Topology-edit policy: density laws, work budgets, and the revision fence.

/// Topology revision; undo rewinds it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct TopologyRevision(pub u32);

impl TopologyRevision {
    /// The next revision, wrapping at the limit.
    #[must_use]
    pub fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// Default topology-edit policy for sculpt strokes.
#[derive(Clone, Copy, Debug)]
pub struct RemeshPolicy {
    /// Target edge length as a fraction of the dab radius.
    pub target_fraction_of_radius: f64,
    /// Split when an edge exceeds the target by this factor.
    pub split_hysteresis: f64,
    /// Collapse edges shorter than this fraction of the target.
    pub collapse_hysteresis: f64,
    /// Footprint edges considered per dab.
    pub max_candidates_per_dab: usize,
    /// Topology edits allowed per dab.
    pub max_operations_per_dab: usize,
    /// Densification passes per dab.
    pub max_densify_sweeps: usize,
    /// Journal bytes one dab may append.
    pub max_journal_bytes_per_dab: usize,
    /// Journal bytes one stroke may append.
    pub max_journal_bytes_per_stroke: usize,
    /// Face groups one stroke may add.
    pub max_added_groups_per_stroke: usize,
    /// Face groups one session may add.
    pub max_added_groups_per_session: usize,
    /// Cap on the target edge length in millimeters; `None` is uncapped.
    pub max_target_mm: Option<f64>,
}

impl RemeshPolicy {
    /// Return the default policy.
    pub fn standard() -> Self {
        Self {
            target_fraction_of_radius: 1.0 / 6.0,
            split_hysteresis: 4.0 / 3.0,
            collapse_hysteresis: 4.0 / 5.0,
            max_candidates_per_dab: 512,
            max_operations_per_dab: 48,
            max_densify_sweeps: 3,
            max_journal_bytes_per_dab: 256 * 1024,
            max_journal_bytes_per_stroke: 32 * 1024 * 1024,
            max_added_groups_per_stroke: 50_000,
            max_added_groups_per_session: 100_000,
            max_target_mm: None,
        }
    }

    /// Target edge length for a dab radius, capped by `max_target_mm`.
    pub fn target_for_radius(&self, radius: f64) -> Option<f64> {
        if radius.is_finite() && radius > 0.0 {
            let target = radius * self.target_fraction_of_radius;
            if !target.is_finite() || target <= 0.0 {
                return None;
            }
            Some(match self.max_target_mm {
                Some(cap) if cap.is_finite() && cap > 0.0 => target.min(cap),
                _ => target,
            })
        } else {
            None
        }
    }

    /// Whether an edge of `length` should split for `target`; non-finite lengths never split.
    pub fn should_split(&self, length: f64, target: f64) -> bool {
        length.is_finite()
            && target > 0.0
            && self.split_hysteresis.is_finite()
            && self.split_hysteresis > 0.0
            && length > target * self.split_hysteresis
    }

    /// Largest edge length that may collapse for `target`; edges at or above it are kept.
    pub fn collapse_threshold(&self, target: f64) -> f64 {
        if !target.is_finite()
            || target <= 0.0
            || !self.collapse_hysteresis.is_finite()
            || self.collapse_hysteresis <= 0.0
        {
            return 0.0;
        }
        let threshold = target * self.collapse_hysteresis;
        if threshold.is_finite() && threshold > 0.0 {
            threshold
        } else {
            0.0
        }
    }

    /// Face groups still allowed by the stroke and session caps.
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

#[cfg(test)]
mod tests {
    use super::RemeshPolicy;

    #[test]
    fn invalid_policy_factors_refuse_split_and_collapse() {
        let mut policy = RemeshPolicy::standard();
        policy.target_fraction_of_radius = f64::NAN;
        assert_eq!(policy.target_for_radius(2.0), None);

        let mut policy = RemeshPolicy::standard();
        policy.split_hysteresis = f64::NAN;
        assert!(!policy.should_split(10.0, 1.0));
        policy.split_hysteresis = -1.0;
        assert!(!policy.should_split(10.0, 1.0));

        let mut policy = RemeshPolicy::standard();
        policy.collapse_hysteresis = f64::NAN;
        assert_eq!(policy.collapse_threshold(1.0), 0.0);
        policy.collapse_hysteresis = f64::INFINITY;
        assert_eq!(policy.collapse_threshold(1.0), 0.0);
        policy.collapse_hysteresis = -1.0;
        assert_eq!(policy.collapse_threshold(-1.0), 0.0);
        let mut policy = RemeshPolicy::standard();
        policy.collapse_hysteresis = 0.8;
        assert_eq!(policy.collapse_threshold(-1.0), 0.0);
        assert_eq!(policy.collapse_threshold(f64::INFINITY), 0.0);
    }
}
