//! Unit tests for private-acceptance result shaping and corpus verification.

use glam::{DQuat, DVec3};

use occluview_align::{
    AlignmentCandidate, AlignmentSearchResult, CandidateEvidence, CandidateId, Completion,
    Confidence, EvidenceReason, InputCheck, Metric, MissingReason, RefinementTermination,
    ResidualSummary, Rigid, SearchProfile, SearchProvenance, SearchSettings, SearchWork,
};

use super::{
    not_verified_result, overlap_fraction, pose_result, residual_numbers, verify_corpus_unchanged,
};
use crate::manifest::{
    AssetSpec, Case, ConfidenceSpec, Expectation, ExpectedReason, NormalPolicySpec, ProfileSpec,
    RegionSpec, SearchSpec,
};

#[test]
#[should_panic(expected = "pose_result requires a pose expectation")]
fn pose_result_rejects_a_not_verified_case() {
    let case = Case {
        id: "case_0123456789ab".into(),
        moving: AssetSpec {
            file: "arch/moving.stl".into(),
            scale_to_mm: 1.0,
        },
        fixed: AssetSpec {
            file: "arch/fixed.stl".into(),
            scale_to_mm: 1.0,
        },
        search: SearchSpec {
            normal_policy: NormalPolicySpec::Match,
            profile: ProfileSpec::Standard,
            top_k: 3,
            reference_regions: RegionSpec::AllEligible,
            wall_limit_ms: 1_000,
        },
        expectation: Expectation::NotVerified {
            maximum_confidence: ConfidenceSpec::Probable,
            required_reason: ExpectedReason::InsufficientSupport,
        },
    };
    let result = AlignmentSearchResult {
        candidates: vec![AlignmentCandidate {
            id: CandidateId {
                family: 0,
                proposal: 0,
            },
            pose: Rigid::IDENTITY,
            confidence: Confidence::Weak,
            evidence: CandidateEvidence::default(),
            reasons: vec![EvidenceReason::InsufficientSupport],
            seeds: Vec::new(),
            refinement: RefinementTermination::NotStarted,
        }],
        completion: Completion::Complete,
        input_check: InputCheck::Complete,
        work: SearchWork::default(),
        provenance: SearchProvenance {
            settings: SearchSettings::for_profile(SearchProfile::Standard),
            threshold_set_id: "private-acceptance-test",
            algorithm_version: 1,
            input_revisions: [0, 0],
            masked: [false, false],
        },
    };
    let _ = pose_result(&case, &result);
}

#[test]
fn non_finite_or_out_of_range_measurements_are_rejected() {
    assert_eq!(overlap_fraction(Metric::Measured(f64::NAN)), None);
    assert_eq!(overlap_fraction(Metric::Measured(-0.1)), None);
    assert_eq!(overlap_fraction(Metric::Measured(1.1)), None);
    assert_eq!(overlap_fraction(Metric::Measured(0.0)), Some(0.0));
    assert_eq!(overlap_fraction(Metric::Measured(1.0)), Some(1.0));
    assert_eq!(
        overlap_fraction(Metric::Missing(MissingReason::NoSupport)),
        None
    );
    let valid = ResidualSummary {
        median: 0.1,
        rms: 0.2,
        p95: 0.3,
    };
    assert_eq!(
        residual_numbers(Metric::Measured(valid)),
        (Some(0.2), Some(0.3))
    );
    assert_eq!(
        residual_numbers(Metric::Measured(ResidualSummary {
            median: -0.1,
            ..valid
        })),
        (None, None)
    );
    assert_eq!(
        residual_numbers(Metric::Measured(ResidualSummary { rms: -0.2, ..valid })),
        (None, None)
    );
    assert_eq!(
        residual_numbers(Metric::Measured(ResidualSummary { p95: 0.05, ..valid })),
        (None, None)
    );
    assert_eq!(
        residual_numbers(Metric::Measured(ResidualSummary {
            p95: f64::NAN,
            ..valid
        })),
        (None, None)
    );
    assert_eq!(
        residual_numbers(Metric::Missing(MissingReason::NoSupport)),
        (None, None)
    );
}

#[test]
fn infinite_residual_values_are_rejected() {
    let valid = ResidualSummary {
        median: 0.1,
        rms: 0.2,
        p95: 0.3,
    };
    for summary in [
        ResidualSummary {
            rms: f64::INFINITY,
            ..valid
        },
        ResidualSummary {
            p95: f64::INFINITY,
            ..valid
        },
    ] {
        assert_eq!(residual_numbers(Metric::Measured(summary)), (None, None));
    }
}

#[test]
fn pose_result_accepts_a_candidate_within_every_bound() {
    let case = crate::valid_pose_case("case_0123456789ab");
    let result = AlignmentSearchResult {
        candidates: vec![AlignmentCandidate {
            id: CandidateId {
                family: 0,
                proposal: 0,
            },
            pose: Rigid::IDENTITY,
            confidence: Confidence::Probable,
            evidence: CandidateEvidence {
                overlap_smaller: Metric::Measured(0.75),
                euclidean_mm: Metric::Measured(ResidualSummary {
                    median: 0.0,
                    rms: 0.25,
                    p95: 0.5,
                }),
                ..CandidateEvidence::default()
            },
            reasons: Vec::new(),
            seeds: Vec::new(),
            refinement: RefinementTermination::NotStarted,
        }],
        completion: Completion::Complete,
        input_check: InputCheck::Complete,
        work: SearchWork::default(),
        provenance: SearchProvenance {
            settings: SearchSettings::for_profile(SearchProfile::Standard),
            threshold_set_id: "private-acceptance-test",
            algorithm_version: 1,
            input_revisions: [0, 0],
            masked: [false, false],
        },
    };
    let row = pose_result(&case, &result);
    assert!(row.passed);
    assert_eq!(row.rotation_error_deg, Some(0.0));
    assert_eq!(row.translation_error_mm, Some(0.0));
    assert_eq!(row.maximum_control_landmark_error_mm, Some(0.0));
}

#[test]
fn pose_result_fails_when_a_pose_or_quality_bound_is_exceeded() {
    let case = crate::valid_pose_case("case_0123456789ab");
    let passing = AlignmentSearchResult {
        candidates: vec![AlignmentCandidate {
            id: CandidateId {
                family: 0,
                proposal: 0,
            },
            pose: Rigid::IDENTITY,
            confidence: Confidence::Probable,
            evidence: CandidateEvidence {
                overlap_smaller: Metric::Measured(0.75),
                euclidean_mm: Metric::Measured(ResidualSummary {
                    median: 0.0,
                    rms: 0.25,
                    p95: 0.5,
                }),
                ..CandidateEvidence::default()
            },
            reasons: Vec::new(),
            seeds: Vec::new(),
            refinement: RefinementTermination::NotStarted,
        }],
        completion: Completion::Complete,
        input_check: InputCheck::Complete,
        work: SearchWork::default(),
        provenance: SearchProvenance {
            settings: SearchSettings::for_profile(SearchProfile::Standard),
            threshold_set_id: "private-acceptance-test",
            algorithm_version: 1,
            input_revisions: [0, 0],
            masked: [false, false],
        },
    };
    assert!(pose_result(&case, &passing).passed);

    let mut translated = passing.clone();
    translated.candidates[0].pose.translation = DVec3::new(2.0, 0.0, 0.0);
    assert!(!pose_result(&case, &translated).passed);

    let mut rotated = passing.clone();
    rotated.candidates[0].pose.rotation = DQuat::from_rotation_x(10.0_f64.to_radians());
    assert!(!pose_result(&case, &rotated).passed);

    let mut weak = passing.clone();
    weak.candidates[0].confidence = Confidence::Weak;
    assert!(!pose_result(&case, &weak).passed);

    let mut low_overlap = passing.clone();
    low_overlap.candidates[0].evidence.overlap_smaller = Metric::Measured(0.25);
    assert!(!pose_result(&case, &low_overlap).passed);

    let mut high_rms = passing.clone();
    high_rms.candidates[0].evidence.euclidean_mm = Metric::Measured(ResidualSummary {
        median: 0.0,
        rms: 1.5,
        p95: 0.5,
    });
    assert!(!pose_result(&case, &high_rms).passed);

    let mut high_p95 = passing.clone();
    high_p95.candidates[0].evidence.euclidean_mm = Metric::Measured(ResidualSummary {
        median: 0.0,
        rms: 0.25,
        p95: 1.5,
    });
    assert!(!pose_result(&case, &high_p95).passed);

    let mut deadline = passing.clone();
    deadline.completion = Completion::Deadline;
    assert!(!pose_result(&case, &deadline).passed);

    let mut partial = passing.clone();
    partial.input_check = InputCheck::Partial {
        checked: 0,
        total: 1,
    };
    assert!(!pose_result(&case, &partial).passed);

    let mut landmark_case = crate::valid_pose_case("case_0123456789ab");
    if let Expectation::Pose {
        maximum_control_landmark_error_mm,
        ..
    } = &mut landmark_case.expectation
    {
        *maximum_control_landmark_error_mm = 0.1;
    }
    let mut landmark_result = passing.clone();
    landmark_result.candidates[0].pose.translation = DVec3::new(0.5, 0.0, 0.0);
    assert!(!pose_result(&landmark_case, &landmark_result).passed);
}

#[test]
fn not_verified_result_enforces_the_ceiling_and_complete_search() {
    let mut case = crate::valid_pose_case("case_0123456789ab");
    case.expectation = Expectation::NotVerified {
        maximum_confidence: ConfidenceSpec::Probable,
        required_reason: ExpectedReason::InsufficientSupport,
    };
    let result = AlignmentSearchResult {
        candidates: vec![AlignmentCandidate {
            id: CandidateId {
                family: 0,
                proposal: 0,
            },
            pose: Rigid::IDENTITY,
            confidence: Confidence::Weak,
            evidence: CandidateEvidence::default(),
            reasons: vec![EvidenceReason::InsufficientSupport],
            seeds: Vec::new(),
            refinement: RefinementTermination::NotStarted,
        }],
        completion: Completion::Complete,
        input_check: InputCheck::Complete,
        work: SearchWork::default(),
        provenance: SearchProvenance {
            settings: SearchSettings::for_profile(SearchProfile::Standard),
            threshold_set_id: "private-acceptance-test",
            algorithm_version: 1,
            input_revisions: [0, 0],
            masked: [false, false],
        },
    };
    let row = not_verified_result(&case, &result);
    assert!(row.passed);
    assert_eq!(row.reasons, vec!["insufficient_support"]);
    assert!(row.rotation_error_deg.is_none());
    assert!(row.maximum_control_landmark_error_mm.is_none());
    let mut partial = result.clone();
    partial.input_check = InputCheck::Partial {
        checked: 0,
        total: 1,
    };
    assert!(!not_verified_result(&case, &partial).passed);
    let mut deadline = result.clone();
    deadline.completion = Completion::Deadline;
    assert!(!not_verified_result(&case, &deadline).passed);
}

#[test]
#[should_panic(expected = "private corpus changed during acceptance")]
fn a_changed_private_asset_fails_closed() {
    let root = crate::TempDir::new();
    let root_path = root.0.canonicalize().expect("fixture root canonicalizes");
    std::fs::create_dir(root_path.join("arch")).expect("fixture directory creates");
    let case = crate::valid_pose_case("case_0123456789ab");
    let manifest = crate::manifest_with(vec![case]);
    let moving = manifest.cases[0].moving.file.clone();
    let fixed = manifest.cases[0].fixed.file.clone();
    std::fs::write(root_path.join(&moving), b"solid moving\n").expect("fixture asset writes");
    std::fs::write(root_path.join(&fixed), b"solid fixed\n").expect("fixture asset writes");
    let case_id = manifest.cases[0].id.clone();
    let records = vec![
        (
            case_id.clone(),
            moving.clone(),
            crate::receipt::sha256(b"solid moving\n"),
        ),
        (case_id, fixed, crate::receipt::sha256(b"solid fixed\n")),
    ];
    std::fs::write(root_path.join(&moving), b"solid changed\n").expect("fixture asset writes");
    verify_corpus_unchanged(&manifest, &root_path, &records);
}
