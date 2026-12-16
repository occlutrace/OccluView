//! Confidence classification tests: cutoffs, precedence and incomplete evidence.

use super::*;
use crate::{CandidateEvidence, CandidateId, PassStatus, RefinementTermination, Rigid, SeedOrigin};

type ClauseCase = (fn(&mut AlignmentCandidate), EvidenceReason, Confidence);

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
            common_area_mm2: Metric::Measured(200.0),
            effective_cells: Metric::Measured(200),
            euclidean_mm: Metric::Measured(ResidualSummary {
                median: 0.01,
                rms: 0.02,
                p95: 0.04,
            }),
            info_eigenvalues: Metric::Measured([0.004, 0.01, 0.05, 0.2, 0.3, 0.4]),
            inlier_ratio: Metric::Measured(0.95),
            orientation_fraction: Metric::Measured(1.0),
            reciprocal_fraction: Metric::Measured(0.95),
            rival_gap: Metric::Measured(0.2),
            holdout_ratio: Metric::Measured(1.0),
            jackknife_mm_deg: Metric::Measured([0.01, 0.05]),
            verification: PassStatus::Complete,
            holdout: PassStatus::Complete,
            jackknife: PassStatus::Complete,
            rival_probes: PassStatus::Complete,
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
    let weak: [fn(&mut CandidateEvidence); 12] = [
        |e| e.overlap_smaller = Metric::Measured(0.19),
        |e| e.common_area_mm2 = Metric::Measured(24.0),
        |e| e.effective_cells = Metric::Measured(63),
        |e| {
            e.euclidean_mm = Metric::Measured(ResidualSummary {
                median: 0.16,
                rms: 0.20,
                p95: 0.3,
            });
        },
        |e| {
            e.euclidean_mm = Metric::Measured(ResidualSummary {
                median: 0.01,
                rms: 0.26,
                p95: 0.04,
            });
        },
        |e| {
            e.euclidean_mm = Metric::Measured(ResidualSummary {
                median: 0.01,
                rms: 0.02,
                p95: 0.51,
            });
        },
        |e| e.inlier_ratio = Metric::Measured(0.69),
        |e| e.orientation_fraction = Metric::Measured(0.74),
        |e| e.reciprocal_fraction = Metric::Measured(0.69),
        |e| e.holdout_ratio = Metric::Measured(1.76),
        |e| e.holdout = PassStatus::Incomplete,
        |e| e.jackknife = PassStatus::Incomplete,
    ];
    for change in weak {
        let mut c = base.clone();
        change(&mut c.evidence);
        classify(&mut c);
        assert_eq!(c.confidence, Confidence::Weak);
    }
    for change in [
        |e: &mut CandidateEvidence| e.info_eigenvalues = Metric::Measured([0.0; 6]),
        |e: &mut CandidateEvidence| e.rival_gap = Metric::Measured(0.149),
        |e: &mut CandidateEvidence| e.jackknife_mm_deg = Metric::Measured([0.31, 0.0]),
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
fn a_verification_cutoff_miss_alone_keeps_the_candidate_probable() {
    let base = clause_fixture();
    let downgrades: [fn(&mut CandidateEvidence); 13] = [
        |e| e.overlap_smaller = Metric::Measured(0.59),
        |e| e.common_area_mm2 = Metric::Measured(99.0),
        |e| e.effective_cells = Metric::Measured(127),
        |e| {
            e.euclidean_mm = Metric::Measured(ResidualSummary {
                median: 0.06,
                rms: 0.07,
                p95: 0.1,
            });
        },
        |e| {
            e.euclidean_mm = Metric::Measured(ResidualSummary {
                median: 0.01,
                rms: 0.09,
                p95: 0.12,
            });
        },
        |e| {
            e.euclidean_mm = Metric::Measured(ResidualSummary {
                median: 0.01,
                rms: 0.02,
                p95: 0.16,
            });
        },
        |e| e.inlier_ratio = Metric::Measured(0.89),
        |e| e.orientation_fraction = Metric::Measured(0.89),
        |e| e.reciprocal_fraction = Metric::Measured(0.89),
        |e| e.holdout_ratio = Metric::Measured(1.26),
        |e| e.jackknife_mm_deg = Metric::Measured([0.11, 0.05]),
        |e| e.jackknife_mm_deg = Metric::Measured([0.01, 0.26]),
        |e| e.info_eigenvalues = Metric::Measured([0.001, 0.01, 0.05, 0.2, 0.3, 0.4]),
    ];
    for change in downgrades {
        let mut candidate = base.clone();
        change(&mut candidate.evidence);
        classify(&mut candidate);
        assert_eq!(candidate.confidence, Confidence::Probable);
    }
    let mut incomplete = base;
    incomplete.evidence.verification = PassStatus::Incomplete;
    classify(&mut incomplete);
    assert_eq!(incomplete.confidence, Confidence::Probable);
}

#[test]
fn a_degenerate_information_metric_is_ambiguous() {
    let mut candidate = clause_fixture();
    candidate.evidence.info_eigenvalues = Metric::Missing(MissingReason::Degenerate);
    classify(&mut candidate);
    assert_eq!(candidate.confidence, Confidence::Ambiguous);
    assert!(
        candidate
            .reasons
            .contains(&EvidenceReason::UnobservableMotion)
    );
}

fn assert_failed_clauses_record_reasons() {
    let cases: [ClauseCase; 8] = [
        (
            |c| c.evidence.overlap_smaller = Metric::Measured(0.19),
            EvidenceReason::InsufficientSupport,
            Confidence::Weak,
        ),
        (
            |c| c.evidence.orientation_fraction = Metric::Measured(0.74),
            EvidenceReason::PolicyConflict,
            Confidence::Weak,
        ),
        (
            |c| c.evidence.orientation_fraction = Metric::Missing(MissingReason::NoSupport),
            EvidenceReason::MissingNormals,
            Confidence::Weak,
        ),
        (
            |c| c.evidence.info_eigenvalues = Metric::Measured([0.0; 6]),
            EvidenceReason::UnobservableMotion,
            Confidence::Ambiguous,
        ),
        (
            |c| c.evidence.rival_gap = Metric::Measured(0.149),
            EvidenceReason::CloseRival,
            Confidence::Ambiguous,
        ),
        (
            |c| c.evidence.jackknife_mm_deg = Metric::Measured([0.31, 0.0]),
            EvidenceReason::UnobservableMotion,
            Confidence::Ambiguous,
        ),
        (
            |c| c.evidence.rival_gap = Metric::Missing(MissingReason::NoSupport),
            EvidenceReason::UniquenessNotEstablished,
            Confidence::Probable,
        ),
        (
            |c| c.evidence.rival_probes = PassStatus::Incomplete,
            EvidenceReason::UniquenessNotEstablished,
            Confidence::Probable,
        ),
    ];
    for (change, reason, confidence) in cases {
        let mut candidate = clause_fixture();
        change(&mut candidate);
        classify(&mut candidate);
        assert_eq!(candidate.confidence, confidence);
        assert!(candidate.reasons.contains(&reason), "{reason:?} missing");
    }
}

fn assert_incomplete_and_local_searches_downgrade() {
    let mut partial = clause_fixture();
    classify_candidate(
        &mut partial,
        Completion::Complete,
        InputCheck::Partial {
            checked: 0,
            total: 1,
        },
        SearchProfile::Standard,
    );
    assert_eq!(partial.confidence, Confidence::Weak);
    assert!(partial.reasons.contains(&EvidenceReason::UnvalidatedInput));

    let mut late = clause_fixture();
    classify_candidate(
        &mut late,
        Completion::Deadline,
        InputCheck::Complete,
        SearchProfile::Standard,
    );
    assert_eq!(late.confidence, Confidence::Probable);
    assert!(late.reasons.contains(&EvidenceReason::BudgetExhausted));

    let mut local = clause_fixture();
    classify_candidate(
        &mut local,
        Completion::Complete,
        InputCheck::Complete,
        SearchProfile::Local,
    );
    assert_eq!(local.confidence, Confidence::Probable);
    assert!(
        local
            .reasons
            .contains(&EvidenceReason::UniquenessNotEstablished)
    );
}

#[test]
fn each_failed_clause_records_its_evidence_reason() {
    assert_failed_clauses_record_reasons();
    assert_incomplete_and_local_searches_downgrade();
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
    c.evidence.rival_probes = PassStatus::Incomplete;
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
        rms: 0.0,
        p95: 0.0,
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

#[test]
fn exact_verification_cutoffs_still_verify() {
    let mut candidate = clause_fixture();
    candidate.evidence.overlap_smaller = Metric::Measured(0.60);
    candidate.evidence.common_area_mm2 = Metric::Measured(100.0);
    candidate.evidence.effective_cells = Metric::Measured(128);
    candidate.evidence.euclidean_mm = Metric::Measured(ResidualSummary {
        median: 0.05,
        rms: 0.08,
        p95: 0.15,
    });
    candidate.evidence.inlier_ratio = Metric::Measured(0.90);
    candidate.evidence.orientation_fraction = Metric::Measured(0.90);
    candidate.evidence.reciprocal_fraction = Metric::Measured(0.90);
    candidate.evidence.rival_gap = Metric::Measured(0.15);
    candidate.evidence.holdout_ratio = Metric::Measured(1.25);
    candidate.evidence.jackknife_mm_deg = Metric::Measured([0.10, 0.25]);
    candidate.evidence.info_eigenvalues = Metric::Measured([0.002, 0.01, 0.05, 0.2, 0.3, 0.4]);
    classify(&mut candidate);
    assert_eq!(candidate.confidence, Confidence::Verified);
}

#[test]
fn exact_support_cutoffs_still_reach_probable() {
    let mut candidate = clause_fixture();
    candidate.evidence.overlap_smaller = Metric::Measured(0.20);
    candidate.evidence.common_area_mm2 = Metric::Measured(25.0);
    candidate.evidence.effective_cells = Metric::Measured(64);
    candidate.evidence.euclidean_mm = Metric::Measured(ResidualSummary {
        median: 0.15,
        rms: 0.25,
        p95: 0.50,
    });
    classify(&mut candidate);
    assert_eq!(candidate.confidence, Confidence::Probable);
}
