//! Confidence classes from independent geometric support and information (Gelfand
//! et al., Geometrically Stable Sampling for the ICP Algorithm, 3DIM 2003). Cutoffs
//! are engineering criteria, not probabilities or clinical certification.

use crate::{
    AlignmentCandidate, CandidateEvidence, Completion, Confidence, EvidenceReason, InputCheck,
    Metric, MissingReason, ResidualSummary, SearchProfile,
};

fn finite_non_negative(metric: Metric<f64>) -> Option<f64> {
    match metric {
        Metric::Measured(v) if v.is_finite() && v >= 0. => Some(v),
        _ => None,
    }
}

fn valid_residual(metric: Metric<ResidualSummary>) -> Option<ResidualSummary> {
    match metric {
        Metric::Measured(v)
            if [v.median, v.rms, v.p95]
                .into_iter()
                .all(|x| x.is_finite() && x >= 0.)
                && v.p95 >= v.median =>
        {
            Some(v)
        }
        _ => None,
    }
}

fn push_reason(candidate: &mut AlignmentCandidate, evidence_reason: EvidenceReason) {
    if !candidate.reasons.contains(&evidence_reason) {
        candidate.reasons.push(evidence_reason);
    }
}

/// Support metrics of one candidate: overlap fraction, common area, cell count and
/// residual; `from_evidence` returns `None` when one is missing or out of range.
pub(crate) struct Support {
    overlap: f64,
    area: f64,
    cells: u32,
    residual: ResidualSummary,
}

impl Support {
    pub(crate) fn from_evidence(evidence: &CandidateEvidence) -> Option<Self> {
        let Metric::Measured(cells) = evidence.effective_cells else {
            return None;
        };
        Some(Self {
            overlap: finite_non_negative(evidence.overlap_smaller).filter(|v| *v <= 1.)?,
            area: finite_non_negative(evidence.common_area_mm2)?,
            cells,
            residual: valid_residual(evidence.euclidean_mm)?,
        })
    }

    /// True when every support cutoff is met; below it a candidate cannot reach `Verified`.
    pub(crate) fn sufficient(&self) -> bool {
        self.overlap >= 0.20
            && self.area >= 25.
            && self.cells >= 64
            && self.residual.median <= 0.15
            && self.residual.rms <= 0.25
            && self.residual.p95 <= 0.50
    }
}

/// Set the confidence class from independent evidence; incomplete work never verifies.
#[expect(
    clippy::too_many_lines,
    reason = "explicit ordered confidence clauses with distinct missing-evidence semantics"
)]
pub(crate) fn classify_candidate(
    candidate: &mut AlignmentCandidate,
    completion: Completion,
    input: InputCheck,
    profile: SearchProfile,
) {
    candidate.confidence = Confidence::Weak;
    if input != InputCheck::Complete {
        push_reason(candidate, EvidenceReason::UnvalidatedInput);
        return;
    }
    if candidate
        .reasons
        .contains(&EvidenceReason::SuspectedUnitsOrDeformation)
        || candidate.reasons.contains(&EvidenceReason::PolicyConflict)
    {
        return;
    }
    let evidence = &candidate.evidence;
    let Some(support) = Support::from_evidence(evidence).filter(Support::sufficient) else {
        push_reason(candidate, EvidenceReason::InsufficientSupport);
        return;
    };
    if !evidence.holdout_complete {
        return;
    }
    let Support {
        overlap,
        area,
        cells,
        residual,
    } = support;
    let smallest_eigenvalue = match evidence.info_eigenvalues {
        Metric::Measured(values)
            if values.into_iter().all(|v| v.is_finite() && v >= 0.)
                && values.windows(2).all(|pair| pair[0] <= pair[1]) =>
        {
            Some(values[0])
        }
        Metric::Missing(MissingReason::Degenerate) => None,
        _ => return,
    };
    if smallest_eigenvalue.is_none_or(|v| v < 0.0001) {
        candidate.confidence = Confidence::Ambiguous;
        push_reason(candidate, EvidenceReason::UnobservableMotion);
        return;
    }
    let gap = finite_non_negative(evidence.rival_gap).filter(|v| *v <= 1.);
    if gap.is_some_and(|v| v < 0.15) {
        candidate.confidence = Confidence::Ambiguous;
        push_reason(candidate, EvidenceReason::CloseRival);
        return;
    }
    let drift = match evidence.jackknife_mm_deg {
        Metric::Measured(d) if d.into_iter().all(|v| v.is_finite() && v >= 0.) => d,
        _ => return,
    };
    if drift[0] > 0.30 || drift[1] > 1. {
        candidate.confidence = Confidence::Ambiguous;
        push_reason(candidate, EvidenceReason::UnobservableMotion);
        return;
    }
    let Some(inlier) = finite_non_negative(evidence.inlier_ratio).filter(|v| *v <= 1.) else {
        return;
    };
    let Some(orientation) = finite_non_negative(evidence.orientation_fraction).filter(|v| *v <= 1.) else {
        push_reason(candidate, EvidenceReason::MissingNormals);
        return;
    };
    let Some(reciprocal) = finite_non_negative(evidence.reciprocal_fraction).filter(|v| *v <= 1.) else {
        return;
    };
    let Some(holdout) = finite_non_negative(evidence.holdout_ratio) else {
        return;
    };
    // A scan facing both ways says nothing about how the surfaces face each other.
    let normals_known = !candidate.reasons.contains(&EvidenceReason::MissingNormals);
    if orientation < 0.75 && normals_known {
        push_reason(candidate, EvidenceReason::PolicyConflict);
        return;
    }
    if inlier < 0.70 || reciprocal < 0.70 || holdout > 1.75 || !evidence.jackknife_complete {
        return;
    }
    let verified = completion == Completion::Complete
        && profile != SearchProfile::Local
        && evidence.verification_complete
        && evidence.rival_probes_complete
        && overlap >= 0.60
        && area >= 100.
        && cells >= 128
        && residual.median <= 0.05
        && residual.rms <= 0.08
        && residual.p95 <= 0.15
        && inlier >= 0.90
        && smallest_eigenvalue.is_some_and(|v| v >= 0.002)
        && orientation >= 0.90
        && reciprocal >= 0.90
        && gap.is_some_and(|v| v >= 0.15)
        && holdout <= 1.25
        && drift[0] <= 0.10
        && drift[1] <= 0.25;
    candidate.confidence = if verified {
        Confidence::Verified
    } else {
        Confidence::Probable
    };
    if !verified && (gap.is_none() || !evidence.rival_probes_complete || profile == SearchProfile::Local) {
        push_reason(candidate, EvidenceReason::UniquenessNotEstablished);
    }
    if completion != Completion::Complete {
        push_reason(candidate, EvidenceReason::BudgetExhausted);
    }
}

#[cfg(test)]
#[path = "confidence_tests.rs"]
mod tests;
