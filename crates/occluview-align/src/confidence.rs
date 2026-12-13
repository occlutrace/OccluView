//! Conservative confidence classes from independent geometric support and
//! information (Gelfand et al. 2003).
//!
//! The cutoffs are engineering criteria, not probabilities or clinical
//! certification. Missing or interrupted evidence never satisfies the
//! Verified cutoffs.

use crate::{
    AlignmentCandidate, Completion, Confidence, EvidenceReason, InputCheck, Metric, MissingReason,
    ResidualSummary, SearchProfile,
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

/// Size and tightness of the common region.
pub(crate) struct Support {
    overlap: f64,
    area: f64,
    cells: u32,
    residual: ResidualSummary,
}

impl Support {
    /// All four measures present and valid, else `None`.
    pub(crate) fn from_evidence(evidence: &crate::CandidateEvidence) -> Option<Self> {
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

    /// Cutoff for a pose that can exceed Weak; registration also uses it to skip jackknife drift.
    pub(crate) fn sufficient(&self) -> bool {
        self.overlap >= 0.20
            && self.area >= 25.
            && self.cells >= 64
            && self.residual.median <= 0.15
            && self.residual.rms <= 0.25
            && self.residual.p95 <= 0.50
    }
}

/// Set the confidence class from independent evidence. Weak takes precedence
/// over unsupported symmetry claims; acceptance and refinement termination do
/// not affect it, and incomplete global work never yields Verified.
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
    // A scan whose own triangles face both ways says nothing about how the
    // two surfaces face each other.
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
mod tests {
    use super::*;
    use crate::{CandidateEvidence, CandidateId, RefinementTermination, Rigid, SeedOrigin};

    // Evidence that satisfies every Verified cutoff; each test changes one field per case.
    fn clause_fixture() -> AlignmentCandidate {
        AlignmentCandidate {
            id: CandidateId {
                family: 0,
                proposal: 0,
            },
            pose: Rigid::IDENTITY,
            confidence: Confidence::Weak,
            reasons: vec![],
            seeds: vec![SeedOrigin::Start],
            refinement: RefinementTermination::StepSmall,
            evidence: CandidateEvidence {
                overlap_smaller: Metric::Measured(0.8),
                common_area_mm2: Metric::Measured(200.),
                effective_cells: Metric::Measured(200),
                euclidean_mm: Metric::Measured(ResidualSummary {
                    median: 0.01,
                    rms: 0.02,
                    p95: 0.04,
                }),
                info_eigenvalues: Metric::Measured([0.004, 0.01, 0.05, 0.2, 0.3, 0.4]),
                inlier_ratio: Metric::Measured(0.95),
                orientation_fraction: Metric::Measured(1.),
                reciprocal_fraction: Metric::Measured(0.95),
                rival_gap: Metric::Measured(0.2),
                holdout_ratio: Metric::Measured(1.),
                jackknife_mm_deg: Metric::Measured([0.01, 0.05]),
                verification_complete: true,
                holdout_complete: true,
                jackknife_complete: true,
                rival_probes_complete: true,
                original_surface_exact: [true; 2],
                ..CandidateEvidence::default()
            },
        }
    }
    fn classify(candidate: &mut AlignmentCandidate) {
        classify_candidate(
            candidate,
            Completion::Complete,
            InputCheck::Complete,
            SearchProfile::Standard,
        );
    }

    #[test]
    fn confidence_cutoffs_and_precedence_are_fixed() {
        let base = clause_fixture();
        let mut good = base.clone();
        classify(&mut good);
        assert_eq!(good.confidence, Confidence::Verified);
        let weak: [fn(&mut CandidateEvidence); 10] = [
            |e| e.overlap_smaller = Metric::Measured(0.19),
            |e| e.common_area_mm2 = Metric::Measured(24.),
            |e| e.effective_cells = Metric::Measured(63),
            |e| {
                e.euclidean_mm = Metric::Measured(ResidualSummary {
                    median: 0.16,
                    rms: 0.20,
                    p95: 0.3,
                });
            },
            |e| e.inlier_ratio = Metric::Measured(0.69),
            |e| e.orientation_fraction = Metric::Measured(0.74),
            |e| e.reciprocal_fraction = Metric::Measured(0.69),
            |e| e.holdout_ratio = Metric::Measured(1.76),
            |e| e.holdout_complete = false,
            |e| e.jackknife_complete = false,
        ];
        for change in weak {
            let mut c = base.clone();
            change(&mut c.evidence);
            classify(&mut c);
            assert_eq!(c.confidence, Confidence::Weak);
        }
        for change in [
            |e: &mut CandidateEvidence| e.info_eigenvalues = Metric::Measured([0.; 6]),
            |e: &mut CandidateEvidence| e.rival_gap = Metric::Measured(0.149),
            |e: &mut CandidateEvidence| e.jackknife_mm_deg = Metric::Measured([0.31, 0.]),
        ] {
            let mut c = base.clone();
            change(&mut c.evidence);
            classify(&mut c);
            assert_eq!(c.confidence, Confidence::Ambiguous);
            c.evidence.overlap_smaller = Metric::Measured(0.01);
            classify(&mut c);
            assert_eq!(c.confidence, Confidence::Weak);
        }
    }

    #[test]
    fn confidence_missing_and_incomplete_evidence_never_certifies() {
        for completion in [
            Completion::Deadline,
            Completion::Cancelled,
            Completion::ResourceLimit,
        ] {
            let mut c = clause_fixture();
            classify_candidate(
                &mut c,
                completion,
                InputCheck::Complete,
                SearchProfile::Standard,
            );
            assert_eq!(c.confidence, Confidence::Probable);
        }
        let mut c = clause_fixture();
        classify_candidate(
            &mut c,
            Completion::Complete,
            InputCheck::Complete,
            SearchProfile::Local,
        );
        assert_eq!(c.confidence, Confidence::Probable);
        c.evidence.rival_probes_complete = false;
        classify(&mut c);
        assert_eq!(c.confidence, Confidence::Probable);
        c.evidence.rival_gap = Metric::Missing(MissingReason::NoSupport);
        classify(&mut c);
        assert_eq!(c.confidence, Confidence::Probable);
        c.evidence.info_eigenvalues = Metric::Missing(MissingReason::NotEvaluated);
        classify(&mut c);
        assert_eq!(c.confidence, Confidence::Weak);
        c = clause_fixture();
        c.evidence.euclidean_mm = Metric::Measured(ResidualSummary {
            median: f64::NAN,
            rms: 0.,
            p95: 0.,
        });
        classify(&mut c);
        assert_eq!(c.confidence, Confidence::Weak);
        c = clause_fixture();
        c.reasons.push(EvidenceReason::SuspectedUnitsOrDeformation);
        classify(&mut c);
        assert_eq!(c.confidence, Confidence::Weak);
        c = clause_fixture();
        classify_candidate(
            &mut c,
            Completion::Complete,
            InputCheck::Partial {
                checked: 0,
                total: 1,
            },
            SearchProfile::Standard,
        );
        assert_eq!(c.confidence, Confidence::Weak);
    }
}
