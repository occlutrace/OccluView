use std::path::Path;
use std::time::Duration;

use glam::{DAffine3, DQuat, DVec3};
use serde::Serialize;

use occluview_align::{
    search_alignment, AlignmentCandidate, AlignmentInput, AlignmentSearchResult, CancelFlag,
    Completion, Confidence, EvidenceReason, InputCheck, MeshInput, Metric, NormalPolicy, PointPair,
    RegionPolicy, ResidualSummary, Rigid, SearchControl, SearchProfile, SearchSettings, Soup,
};
use occluview_formats::dispatch::read_file_bytes;

use super::manifest::{
    confidence_rank, required_confidence, resolve_asset, Case, Expectation, ExpectedReason,
    Manifest, NormalPolicySpec, ProfileSpec, RegionSpec, SearchSpec,
};
use super::receipt::{sha256, SourceRecord};

/// One manifest case's receipt row; `passed` holds the manifest verdict.
#[derive(Clone, Debug, Serialize)]
pub(super) struct CaseResult {
    case_id: String,
    pub(super) passed: bool,
    completion: &'static str,
    input_check_complete: bool,
    confidence: &'static str,
    reasons: Vec<&'static str>,
    candidate_family: u8,
    candidate_proposal: u32,
    candidate_evidence: Vec<CandidateOutcome>,
    rotation_error_deg: Option<f64>,
    translation_error_mm: Option<f64>,
    maximum_control_landmark_error_mm: Option<f64>,
    overlap_smaller: Option<f64>,
    rms_mm: Option<f64>,
    p95_mm: Option<f64>,
    examined_poses: u64,
    iterations: u64,
    elapsed_ms: f64,
}

#[derive(Clone, Debug, Serialize)]
struct CandidateOutcome {
    family: u8,
    proposal: u32,
    confidence: &'static str,
    reasons: Vec<&'static str>,
}

fn confidence_name(confidence: Confidence) -> &'static str {
    match confidence {
        Confidence::Weak => "weak",
        Confidence::Ambiguous => "ambiguous",
        Confidence::Probable => "probable",
        Confidence::Verified => "verified",
    }
}

fn candidate_outcomes(candidates: &[AlignmentCandidate]) -> Vec<CandidateOutcome> {
    candidates
        .iter()
        .map(|candidate| CandidateOutcome {
            family: candidate.id.family,
            proposal: candidate.id.proposal,
            confidence: confidence_name(candidate.confidence),
            reasons: candidate.reasons.iter().map(reason_name).collect(),
        })
        .collect()
}

/// Whether every candidate stays at or below the ceiling and the selected
/// candidate carries the required reason.
pub(super) fn not_verified_candidates_pass(
    result: &AlignmentSearchResult,
    maximum_confidence: Confidence,
    required_selected_reason: &str,
) -> bool {
    let Some(selected) = result.candidates.first() else {
        return false;
    };
    let every_candidate_is_below_ceiling = result.candidates.iter().all(|candidate| {
        confidence_rank(candidate.confidence) <= confidence_rank(maximum_confidence)
    });
    let selected_reason_matches = selected
        .reasons
        .iter()
        .any(|reason| reason_name(reason) == required_selected_reason);
    every_candidate_is_below_ceiling && selected_reason_matches
}

fn reason_name(reason: &EvidenceReason) -> &'static str {
    match reason {
        EvidenceReason::InsufficientSupport => "insufficient_support",
        EvidenceReason::UnobservableMotion => "unobservable_motion",
        EvidenceReason::CloseRival => "close_rival",
        EvidenceReason::PolicyConflict => "policy_conflict",
        EvidenceReason::SuspectedUnitsOrDeformation => "suspected_units_or_deformation",
        EvidenceReason::MissingNormals => "missing_normals",
        EvidenceReason::UnvalidatedInput => "unvalidated_input",
        EvidenceReason::BudgetExhausted => "budget_exhausted",
        EvidenceReason::InvalidSeed => "invalid_seed",
        EvidenceReason::LandmarkRejected(_) => "landmark_rejected",
        EvidenceReason::UniquenessNotEstablished => "uniqueness_not_established",
        EvidenceReason::InvalidTopology => "invalid_topology",
    }
}

fn expected_reason_name(reason: ExpectedReason) -> &'static str {
    match reason {
        ExpectedReason::InsufficientSupport => "insufficient_support",
        ExpectedReason::UnobservableMotion => "unobservable_motion",
        ExpectedReason::CloseRival => "close_rival",
        ExpectedReason::PolicyConflict => "policy_conflict",
        ExpectedReason::SuspectedUnitsOrDeformation => "suspected_units_or_deformation",
        ExpectedReason::MissingNormals => "missing_normals",
        ExpectedReason::UniquenessNotEstablished => "uniqueness_not_established",
        ExpectedReason::InvalidTopology => "invalid_topology",
    }
}

/// Measured overlap fraction in `[0, 1]`, or `None` when missing or outside it.
fn overlap_fraction(metric: Metric<f64>) -> Option<f64> {
    match metric {
        Metric::Measured(value) if value.is_finite() && (0.0..=1.0).contains(&value) => Some(value),
        Metric::Measured(_) | Metric::Missing(_) => None,
    }
}

/// Measured Euclidean RMS and p95 in millimeters; `None` when the summary is
/// missing or non-finite, the median or RMS is negative, or the p95 lies below
/// the median.
fn residual_numbers(metric: Metric<ResidualSummary>) -> (Option<f64>, Option<f64>) {
    match metric {
        Metric::Measured(value)
            if value.median.is_finite()
                && value.rms.is_finite()
                && value.p95.is_finite()
                && value.median >= 0.0
                && value.rms >= 0.0
                && value.p95 >= value.median =>
        {
            (Some(value.rms), Some(value.p95))
        }
        Metric::Measured(_) | Metric::Missing(_) => (None, None),
    }
}

struct LoadedGeometry {
    positions: Vec<f32>,
    indices: Vec<u32>,
    file_sha: [u8; 32],
}

/// Parse an asset, scale its vertices to millimeters, and hash the same bytes.
fn load_mesh(path: &Path, scale_to_mm: f64) -> LoadedGeometry {
    let file_bytes =
        read_file_bytes(path).unwrap_or_else(|_| panic!("case asset could not be read"));
    let file_sha = sha256(file_bytes.as_slice());
    let mesh = file_bytes
        .dispatch()
        .unwrap_or_else(|_| panic!("case asset could not be parsed by the product reader"));
    let mut positions = Vec::with_capacity(mesh.vertices().len() * 3);
    for vertex in mesh.vertices() {
        for coordinate in vertex.position {
            let scaled = f64::from(coordinate) * scale_to_mm;
            let coordinate_mm = scaled as f32;
            assert!(
                scaled.is_finite() && coordinate_mm.is_finite(),
                "scaled asset coordinate is not finite"
            );
            positions.push(coordinate_mm);
        }
    }
    LoadedGeometry {
        positions,
        indices: mesh.indices().to_vec(),
        file_sha,
    }
}

fn search_settings(spec: &SearchSpec) -> SearchSettings {
    SearchSettings {
        normal_policy: match spec.normal_policy {
            NormalPolicySpec::Match => NormalPolicy::Match,
            NormalPolicySpec::Opposed => NormalPolicy::Opposed,
            NormalPolicySpec::Unsigned => NormalPolicy::Unsigned,
        },
        profile: match spec.profile {
            ProfileSpec::Standard => SearchProfile::Standard,
            ProfileSpec::Local => SearchProfile::Local,
        },
        top_k: spec.top_k,
        reference_regions: match spec.reference_regions {
            RegionSpec::AllEligible => RegionPolicy::AllEligible,
        },
        wall_limit: Duration::from_millis(spec.wall_limit_ms),
    }
}

fn confidence_satisfies(actual: Confidence, expected: Confidence) -> bool {
    confidence_rank(actual) >= confidence_rank(expected)
}

fn pose_result(case: &Case, result: &AlignmentSearchResult) -> CaseResult {
    let candidate = &result.candidates[0];
    let mut passed =
        result.completion == Completion::Complete && result.input_check == InputCheck::Complete;
    let mut rotation_error_deg = None;
    let mut translation_error_mm = None;
    let mut maximum_control_landmark_error_mm = None;
    let overlap_smaller = overlap_fraction(candidate.evidence.overlap_smaller);
    let (rms_mm, p95_mm) = residual_numbers(candidate.evidence.euclidean_mm);

    let Expectation::Pose {
        truth,
        transform_tolerance,
        control_landmarks,
        maximum_control_landmark_error_mm: landmark_bound,
        quality,
    } = &case.expectation
    else {
        unreachable!("pose_result requires a pose expectation")
    };

    let expected_rotation = DQuat::from_xyzw(
        truth.rotation_xyzw[0],
        truth.rotation_xyzw[1],
        truth.rotation_xyzw[2],
        truth.rotation_xyzw[3],
    );
    let expected = Rigid::new(expected_rotation, DVec3::from_array(truth.translation_mm));
    let relative = (candidate.pose.rotation * expected.rotation.conjugate()).normalize();
    let angle = 2.0 * relative.w.abs().clamp(-1.0, 1.0).acos().to_degrees();
    let translation = candidate.pose.translation.distance(expected.translation);
    rotation_error_deg = Some(angle);
    translation_error_mm = Some(translation);

    let mut maximum_landmark_error = 0.0_f64;
    for landmark in control_landmarks {
        let moved = candidate.pose.apply(DVec3::from_array(landmark.moving_mm));
        let error = moved.distance(DVec3::from_array(landmark.fixed_mm));
        maximum_landmark_error = maximum_landmark_error.max(error);
    }
    maximum_control_landmark_error_mm = Some(maximum_landmark_error);
    passed &= angle <= transform_tolerance.rotation_deg
        && translation <= transform_tolerance.translation_mm
        && maximum_landmark_error <= *landmark_bound
        && confidence_satisfies(
            candidate.confidence,
            required_confidence(quality.minimum_confidence),
        );
    passed &= overlap_smaller.is_some_and(|value| value >= quality.minimum_overlap_smaller)
        && rms_mm.is_some_and(|value| value <= quality.maximum_rms_mm)
        && p95_mm.is_some_and(|value| value <= quality.maximum_p95_mm);

    CaseResult {
        case_id: case.id.clone(),
        passed,
        completion: match result.completion {
            Completion::Complete => "complete",
            Completion::Deadline => "deadline",
            Completion::Cancelled => "cancelled",
            Completion::NoUsableSurface => "no_usable_surface",
            Completion::ResourceLimit => "resource_limit",
        },
        input_check_complete: result.input_check == InputCheck::Complete,
        confidence: confidence_name(candidate.confidence),
        reasons: candidate.reasons.iter().map(reason_name).collect(),
        candidate_family: candidate.id.family,
        candidate_proposal: candidate.id.proposal,
        candidate_evidence: candidate_outcomes(&result.candidates),
        rotation_error_deg,
        translation_error_mm,
        maximum_control_landmark_error_mm,
        overlap_smaller,
        rms_mm,
        p95_mm,
        examined_poses: result.work.examined_poses,
        iterations: result.work.iterations,
        elapsed_ms: result.work.elapsed.as_secs_f64() * 1000.0,
    }
}

fn not_verified_result(case: &Case, result: &AlignmentSearchResult) -> CaseResult {
    let candidate = &result.candidates[0];
    let Expectation::NotVerified {
        maximum_confidence,
        required_reason,
    } = &case.expectation
    else {
        unreachable!("pose case uses pose_result")
    };
    let expected_reason = expected_reason_name(*required_reason);
    let reasons: Vec<_> = candidate.reasons.iter().map(reason_name).collect();
    let passed = result.completion == Completion::Complete
        && result.input_check == InputCheck::Complete
        && not_verified_candidates_pass(
            result,
            required_confidence(*maximum_confidence),
            expected_reason,
        );
    let (rms_mm, p95_mm) = residual_numbers(candidate.evidence.euclidean_mm);
    CaseResult {
        case_id: case.id.clone(),
        passed,
        completion: match result.completion {
            Completion::Complete => "complete",
            Completion::Deadline => "deadline",
            Completion::Cancelled => "cancelled",
            Completion::NoUsableSurface => "no_usable_surface",
            Completion::ResourceLimit => "resource_limit",
        },
        input_check_complete: result.input_check == InputCheck::Complete,
        confidence: confidence_name(candidate.confidence),
        reasons,
        candidate_family: candidate.id.family,
        candidate_proposal: candidate.id.proposal,
        candidate_evidence: candidate_outcomes(&result.candidates),
        rotation_error_deg: None,
        translation_error_mm: None,
        maximum_control_landmark_error_mm: None,
        overlap_smaller: overlap_fraction(candidate.evidence.overlap_smaller),
        rms_mm,
        p95_mm,
        examined_poses: result.work.examined_poses,
        iterations: result.work.iterations,
        elapsed_ms: result.work.elapsed.as_secs_f64() * 1000.0,
    }
}

/// Run one manifest case; return its receipt row and the two source records.
pub(super) fn run_case(case: &Case, corpus_root: &Path) -> (CaseResult, Vec<SourceRecord>) {
    let moving_path = resolve_asset(corpus_root, &case.moving);
    let fixed_path = resolve_asset(corpus_root, &case.fixed);
    let moving_geometry = load_mesh(&moving_path, case.moving.scale_to_mm);
    let fixed_geometry = load_mesh(&fixed_path, case.fixed.scale_to_mm);
    let records = vec![
        (
            case.id.clone(),
            case.moving.file.clone(),
            moving_geometry.file_sha,
        ),
        (
            case.id.clone(),
            case.fixed.file.clone(),
            fixed_geometry.file_sha,
        ),
    ];

    let moving_soup = Soup {
        positions: &moving_geometry.positions,
        indices: &moving_geometry.indices,
        mask: None,
    };
    let fixed_soup = Soup {
        positions: &fixed_geometry.positions,
        indices: &fixed_geometry.indices,
        mask: None,
    };
    let no_constraints: [PointPair; 0] = [];
    let input = AlignmentInput {
        moving: MeshInput {
            soup: moving_soup,
            world_from_local: DAffine3::IDENTITY,
            revision: 1,
        },
        fixed: MeshInput {
            soup: fixed_soup,
            world_from_local: DAffine3::IDENTITY,
            revision: 2,
        },
        landmarks: &no_constraints,
        seeds: &[],
    };
    let result = search_alignment(
        &input,
        &search_settings(&case.search),
        &SearchControl::new(
            CancelFlag::new(),
            Duration::from_millis(case.search.wall_limit_ms),
        ),
    )
    .unwrap_or_else(|_| panic!("case {} has non-finite alignment input", case.id));
    assert!(
        !result.candidates.is_empty(),
        "case {} returned no candidates",
        case.id
    );
    let case_result = match &case.expectation {
        Expectation::Pose { .. } => pose_result(case, &result),
        Expectation::NotVerified { .. } => not_verified_result(case, &result),
    };
    (case_result, records)
}

/// Re-read every manifest asset and panic unless its SHA-256 equals the record from before the run.
pub(super) fn verify_corpus_unchanged(
    manifest: &Manifest,
    corpus_root: &Path,
    source_records: &[SourceRecord],
) {
    for case in &manifest.cases {
        for asset in [&case.moving, &case.fixed] {
            let path = resolve_asset(corpus_root, asset);
            let bytes = read_file_bytes(&path).expect("private corpus changed during acceptance");
            let before = source_records
                .iter()
                .find(|(case_id, relative, _)| case_id == &case.id && relative == &asset.file)
                .expect("private source snapshot exists")
                .2;
            assert_eq!(
                sha256(bytes.as_slice()),
                before,
                "private corpus changed during acceptance"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::{DQuat, DVec3};

    use occluview_align::{
        AlignmentCandidate, AlignmentSearchResult, CandidateEvidence, CandidateId, Completion,
        Confidence, EvidenceReason, InputCheck, Metric, MissingReason, RefinementTermination,
        ResidualSummary, Rigid, SearchProfile, SearchProvenance, SearchSettings, SearchWork,
    };

    use super::{
        not_verified_result, overlap_fraction, pose_result, residual_numbers,
        verify_corpus_unchanged,
    };
    use crate::manifest::{
        AssetSpec, Case, ConfidenceSpec, Expectation, ExpectedReason, NormalPolicySpec,
        ProfileSpec, RegionSpec, SearchSpec,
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
}
