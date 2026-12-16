//! Confidence classes from geometric support and information; cutoffs are engineering criteria.

use crate::{
    AlignmentCandidate, CandidateEvidence, Completion, Confidence, EvidenceReason, InputCheck,
    Metric, MissingReason, ResidualSummary, SearchProfile,
};

fn finite_non_negative(metric: Metric<f64>) -> Option<f64> {
    match metric {
        Metric::Measured(v) if v.is_finite() && v >= 0.0 => Some(v),
        _ => None,
    }
}

fn valid_residual(metric: Metric<ResidualSummary>) -> Option<ResidualSummary> {
    match metric {
        Metric::Measured(v)
            if [v.median, v.rms, v.p95]
                .into_iter()
                .all(|x| x.is_finite() && x >= 0.0)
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
            overlap: finite_non_negative(evidence.overlap_smaller).filter(|v| *v <= 1.0)?,
            area: finite_non_negative(evidence.common_area_mm2)?,
            cells,
            residual: valid_residual(evidence.euclidean_mm)?,
        })
    }

    /// True when overlap is at least 0.20, common area at least 25 square millimeters,
    /// cells at least 64, and residual median, root mean square and p95 at most 0.15,
    /// 0.25 and 0.50 millimeters.
    pub(crate) fn sufficient(&self) -> bool {
        self.overlap >= 0.20
            && self.area >= 25.0
            && self.cells >= 64
            && self.residual.median <= 0.15
            && self.residual.rms <= 0.25
            && self.residual.p95 <= 0.50
    }
}

struct Agreement {
    inlier: f64,
    orientation: f64,
    reciprocal: f64,
    holdout: f64,
}

struct Metrics {
    support: Support,
    smallest_eigenvalue: f64,
    gap: Option<f64>,
    drift: [f64; 2],
    agreement: Agreement,
}

fn blocked_by_reasons(candidate: &AlignmentCandidate) -> bool {
    candidate
        .reasons
        .contains(&EvidenceReason::SuspectedUnitsOrDeformation)
        || candidate.reasons.contains(&EvidenceReason::PolicyConflict)
}

fn accepted_support(candidate: &mut AlignmentCandidate) -> Option<Support> {
    let support = Support::from_evidence(&candidate.evidence).filter(Support::sufficient);
    let Some(support) = support else {
        push_reason(candidate, EvidenceReason::InsufficientSupport);
        return None;
    };
    if !candidate.evidence.holdout.is_complete() {
        return None;
    }
    Some(support)
}

fn observable_eigenvalue(candidate: &mut AlignmentCandidate) -> Option<f64> {
    let smallest = match candidate.evidence.info_eigenvalues {
        Metric::Measured(values)
            if values.into_iter().all(|v| v.is_finite() && v >= 0.0)
                && values.windows(2).all(|pair| pair[0] <= pair[1]) =>
        {
            Some(values[0])
        }
        Metric::Missing(MissingReason::Degenerate) => None,
        _ => return None,
    };
    if smallest.is_none_or(|v| v < 0.0001) {
        candidate.confidence = Confidence::Ambiguous;
        push_reason(candidate, EvidenceReason::UnobservableMotion);
        return None;
    }
    smallest
}

fn rival_and_drift(candidate: &mut AlignmentCandidate) -> Option<(Option<f64>, [f64; 2])> {
    let gap = finite_non_negative(candidate.evidence.rival_gap).filter(|v| *v <= 1.0);
    if gap.is_some_and(|v| v < 0.15) {
        candidate.confidence = Confidence::Ambiguous;
        push_reason(candidate, EvidenceReason::CloseRival);
        return None;
    }
    let drift = match candidate.evidence.jackknife_mm_deg {
        Metric::Measured(d) if d.into_iter().all(|v| v.is_finite() && v >= 0.0) => d,
        _ => return None,
    };
    if drift[0] > 0.30 || drift[1] > 1.0 {
        candidate.confidence = Confidence::Ambiguous;
        push_reason(candidate, EvidenceReason::UnobservableMotion);
        return None;
    }
    Some((gap, drift))
}

fn observed_agreement(candidate: &mut AlignmentCandidate) -> Option<Agreement> {
    let inlier = finite_non_negative(candidate.evidence.inlier_ratio).filter(|v| *v <= 1.0)?;
    let Some(orientation) =
        finite_non_negative(candidate.evidence.orientation_fraction).filter(|v| *v <= 1.0)
    else {
        push_reason(candidate, EvidenceReason::MissingNormals);
        return None;
    };
    let reciprocal =
        finite_non_negative(candidate.evidence.reciprocal_fraction).filter(|v| *v <= 1.0)?;
    let holdout = finite_non_negative(candidate.evidence.holdout_ratio)?;
    // A scan facing both ways says nothing about how the surfaces face each other.
    let normals_known = !candidate.reasons.contains(&EvidenceReason::MissingNormals);
    if orientation < 0.75 && normals_known {
        push_reason(candidate, EvidenceReason::PolicyConflict);
        return None;
    }
    if inlier < 0.70
        || reciprocal < 0.70
        || holdout > 1.75
        || !candidate.evidence.jackknife.is_complete()
    {
        return None;
    }
    Some(Agreement {
        inlier,
        orientation,
        reciprocal,
        holdout,
    })
}

fn verification_passed(
    completion: Completion,
    profile: SearchProfile,
    evidence: &CandidateEvidence,
    metrics: &Metrics,
) -> bool {
    let Support {
        overlap,
        area,
        cells,
        residual,
    } = metrics.support;
    let agreement = &metrics.agreement;
    completion == Completion::Complete
        && profile != SearchProfile::Local
        && evidence.verification.is_complete()
        && evidence.rival_probes.is_complete()
        && overlap >= 0.60
        && area >= 100.0
        && cells >= 128
        && residual.median <= 0.05
        && residual.rms <= 0.08
        && residual.p95 <= 0.15
        && agreement.inlier >= 0.90
        && metrics.smallest_eigenvalue >= 0.002
        && agreement.orientation >= 0.90
        && agreement.reciprocal >= 0.90
        && metrics.gap.is_some_and(|v| v >= 0.15)
        && agreement.holdout <= 1.25
        && metrics.drift[0] <= 0.10
        && metrics.drift[1] <= 0.25
}

/// Set the confidence class from independent evidence; incomplete work never verifies.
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
    if blocked_by_reasons(candidate) {
        return;
    }
    let Some(support) = accepted_support(candidate) else {
        return;
    };
    let Some(smallest_eigenvalue) = observable_eigenvalue(candidate) else {
        return;
    };
    let Some((gap, drift)) = rival_and_drift(candidate) else {
        return;
    };
    let Some(agreement) = observed_agreement(candidate) else {
        return;
    };
    let metrics = Metrics {
        support,
        smallest_eigenvalue,
        gap,
        drift,
        agreement,
    };
    let verified = verification_passed(completion, profile, &candidate.evidence, &metrics);
    candidate.confidence = if verified {
        Confidence::Verified
    } else {
        Confidence::Probable
    };
    if !verified
        && (metrics.gap.is_none()
            || !candidate.evidence.rival_probes.is_complete()
            || profile == SearchProfile::Local)
    {
        push_reason(candidate, EvidenceReason::UniquenessNotEstablished);
    }
    if completion != Completion::Complete {
        push_reason(candidate, EvidenceReason::BudgetExhausted);
    }
}

#[cfg(test)]
mod tests;
