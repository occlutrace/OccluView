//! Private-corpus acceptance, opt-in and ignored by default, together with the
//! manifest, path and receipt checks that run in every test run. The acceptance
//! contract is in `private-acceptance.md`.
#![allow(clippy::panic, clippy::expect_used)] // a failed acceptance run must stop the harness
#![allow(clippy::cast_possible_truncation)] // asset coordinates are narrowed to f32
#[path = "private_acceptance/case.rs"]
mod case;

#[path = "private_acceptance/manifest.rs"]
mod manifest;

#[path = "private_acceptance/receipt.rs"]
mod receipt;

use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;

use occluview_align::{
    AlignmentCandidate, AlignmentSearchResult, CandidateEvidence, CandidateId, Completion,
    Confidence, EvidenceReason, InputCheck, RefinementTermination, Rigid, SearchProfile,
    SearchProvenance, SearchSettings, SearchWork,
};

use case::{not_verified_candidates_pass, run_case, verify_corpus_unchanged};
use manifest::{resolve_asset, valid_relative_file, validate_manifest};
use receipt::{corpus_digest, receipt_document, sha256, write_progress, SourceRecord};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema_version: u32,
    cases: Vec<Case>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    moving: AssetSpec,
    fixed: AssetSpec,
    search: SearchSpec,
    expectation: Expectation,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AssetSpec {
    file: String,
    scale_to_mm: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchSpec {
    normal_policy: NormalPolicySpec,
    profile: ProfileSpec,
    top_k: usize,
    reference_regions: RegionSpec,
    wall_limit_ms: u64,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum NormalPolicySpec {
    Match,
    Opposed,
    Unsigned,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ProfileSpec {
    Standard,
    Local,
}

/// Manifest region policy subset. This target exposes no ROI mask, so
/// `reference_roi` is rejected at deserialization instead of running without one.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RegionSpec {
    AllEligible,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Expectation {
    Pose {
        truth: TruthPose,
        transform_tolerance: TransformTolerance,
        control_landmarks: Vec<ControlLandmark>,
        maximum_control_landmark_error_mm: f64,
        quality: PoseQualityBounds,
    },
    NotVerified {
        maximum_confidence: ConfidenceSpec,
        required_reason: ExpectedReason,
    },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TruthPose {
    rotation_xyzw: [f64; 4],
    translation_mm: [f64; 3],
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TransformTolerance {
    rotation_deg: f64,
    translation_mm: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ControlLandmark {
    moving_mm: [f64; 3],
    fixed_mm: [f64; 3],
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PoseQualityBounds {
    minimum_confidence: ConfidenceSpec,
    minimum_overlap_smaller: f64,
    maximum_rms_mm: f64,
    maximum_p95_mm: f64,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ConfidenceSpec {
    Weak,
    Ambiguous,
    Probable,
    Verified,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ExpectedReason {
    InsufficientSupport,
    UnobservableMotion,
    CloseRival,
    PolicyConflict,
    SuspectedUnitsOrDeformation,
    MissingNormals,
    UniquenessNotEstablished,
    InvalidTopology,
}

#[test]
#[ignore = "requires an explicitly supplied private manifest and corpus"]
fn private_acceptance_manifest() {
    let manifest_path = PathBuf::from(
        env::var_os("OCCLUVIEW_PRIVATE_MANIFEST")
            .expect("OCCLUVIEW_PRIVATE_MANIFEST is required"),
    );
    let corpus_path = PathBuf::from(
        env::var_os("OCCLUVIEW_PRIVATE_CORPUS")
            .expect("OCCLUVIEW_PRIVATE_CORPUS is required"),
    );
    let result_path = PathBuf::from(
        env::var_os("OCCLUVIEW_PRIVATE_RESULT")
            .expect("OCCLUVIEW_PRIVATE_RESULT is required"),
    );
    let manifest_path = manifest_path
        .canonicalize()
        .expect("private manifest is unavailable");
    let corpus_root = corpus_path
        .canonicalize()
        .expect("private corpus is unavailable");
    assert!(corpus_root.is_dir(), "private corpus is not a directory");
    let manifest_bytes = fs::read(&manifest_path).expect("private manifest is unavailable");
    let manifest_sha = sha256(&manifest_bytes);
    let manifest: Manifest = serde_json::from_slice(&manifest_bytes)
        .unwrap_or_else(|_| panic!("private manifest is invalid JSON or does not match schema"));
    validate_manifest(&manifest);

    let mut results = Vec::with_capacity(manifest.cases.len());
    let mut source_records: Vec<SourceRecord> = Vec::with_capacity(manifest.cases.len() * 2);
    for case in &manifest.cases {
        let (case_result, records) = run_case(case, &corpus_root);
        let passed = case_result.passed;
        results.push(case_result);
        source_records.extend(records);
        write_progress(&result_path, &manifest_sha, &results);
        assert!(passed, "private acceptance case {} did not meet its manifest contract", case.id);
    }

    let manifest_after = fs::read(&manifest_path)
        .expect("private manifest changed during acceptance");
    assert_eq!(sha256(&manifest_after), manifest_sha, "private manifest changed during acceptance");
    verify_corpus_unchanged(&manifest, &corpus_root, &source_records);

    let corpus_sha = corpus_digest(&manifest_sha, &source_records);
    let final_document = receipt_document(&manifest_sha, Some(corpus_sha.as_str()), true, &results);
    fs::write(
        &result_path,
        serde_json::to_vec_pretty(&final_document).expect("acceptance results serialize"),
    )
    .expect("acceptance result writes");
}

#[test]
fn changing_asset_bytes_changes_content_identity_at_same_name_and_size() {
    let before = b"same-name-and-size:AAAA";
    let after = b"same-name-and-size:BBBB";
    assert_eq!(before.len(), after.len());
    let left = corpus_digest(
        &[7; 32],
        &[("case_0123456789ab".into(), "arch/scan.stl".into(), sha256(before))],
    );
    let right = corpus_digest(
        &[7; 32],
        &[("case_0123456789ab".into(), "arch/scan.stl".into(), sha256(after))],
    );
    assert_ne!(left, right);
}

#[test]
fn not_verified_rejects_verified_candidate_after_weak_selected_candidate() {
    let mut result = AlignmentSearchResult {
        candidates: vec![
            AlignmentCandidate {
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
            },
            AlignmentCandidate {
                id: CandidateId {
                    family: 1,
                    proposal: 0,
                },
                pose: Rigid::IDENTITY,
                confidence: Confidence::Verified,
                evidence: CandidateEvidence::default(),
                reasons: vec![EvidenceReason::CloseRival],
                seeds: Vec::new(),
                refinement: RefinementTermination::NotStarted,
            },
        ],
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

    assert!(!not_verified_candidates_pass(
        &result,
        Confidence::Probable,
        "insufficient_support",
    ));

    // With the rival capped at `Ambiguous`, every candidate meets the ceiling; the required reason still applies to the selected candidate only.
    result.candidates[1].confidence = Confidence::Ambiguous;
    assert!(!not_verified_candidates_pass(
        &result,
        Confidence::Probable,
        "close_rival",
    ));
    assert!(not_verified_candidates_pass(
        &result,
        Confidence::Probable,
        "insufficient_support",
    ));

    result.candidates[1].confidence = Confidence::Probable;
    assert!(!not_verified_candidates_pass(
        &result,
        Confidence::Ambiguous,
        "insufficient_support",
    ));

    result.candidates.clear();
    assert!(!not_verified_candidates_pass(
        &result,
        Confidence::Probable,
        "insufficient_support",
    ));
}

/// A valid pose case; each validation test breaks exactly one field.
fn valid_pose_case(id: &str) -> Case {
    Case {
        id: id.to_string(),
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
        expectation: Expectation::Pose {
            truth: TruthPose {
                rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
                translation_mm: [0.0, 0.0, 0.0],
            },
            transform_tolerance: TransformTolerance {
                rotation_deg: 1.0,
                translation_mm: 1.0,
            },
            control_landmarks: vec![
                ControlLandmark {
                    moving_mm: [0.0, 0.0, 0.0],
                    fixed_mm: [0.0, 0.0, 0.0],
                },
                ControlLandmark {
                    moving_mm: [1.0, 0.0, 0.0],
                    fixed_mm: [1.0, 0.0, 0.0],
                },
                ControlLandmark {
                    moving_mm: [0.0, 1.0, 0.0],
                    fixed_mm: [0.0, 1.0, 0.0],
                },
            ],
            maximum_control_landmark_error_mm: 1.0,
            quality: PoseQualityBounds {
                minimum_confidence: ConfidenceSpec::Probable,
                minimum_overlap_smaller: 0.5,
                maximum_rms_mm: 1.0,
                maximum_p95_mm: 1.0,
            },
        },
    }
}

fn manifest_with(cases: Vec<Case>) -> Manifest {
    Manifest {
        schema_version: 1,
        cases,
    }
}

#[test]
fn a_valid_manifest_passes_validation() {
    validate_manifest(&manifest_with(vec![valid_pose_case("case_0123456789ab")]));
}

#[test]
fn manifest_deserialization_rejects_unknown_fields() {
    let error = serde_json::from_str::<Manifest>(
        r#"{"schema_version":1,"cases":[],"unexpected":true}"#,
    );
    assert!(error.is_err());
}

#[test]
#[should_panic(expected = "unsupported private manifest schema")]
fn manifest_validation_fails_closed_on_an_unknown_schema() {
    let mut manifest = manifest_with(vec![valid_pose_case("case_0123456789ab")]);
    manifest.schema_version = 2;
    validate_manifest(&manifest);
}

#[test]
#[should_panic(expected = "no cases")]
fn manifest_validation_fails_closed_on_zero_fixtures() {
    validate_manifest(&manifest_with(Vec::new()));
}

#[test]
#[should_panic(expected = "must be a random case_<12 hex> token")]
fn manifest_validation_fails_closed_on_a_malformed_case_id() {
    validate_manifest(&manifest_with(vec![valid_pose_case("case_0123456789AB")]));
}

#[test]
#[should_panic(expected = "duplicate case ID")]
fn manifest_validation_fails_closed_on_duplicate_case_ids() {
    validate_manifest(&manifest_with(vec![
        valid_pose_case("case_0123456789ab"),
        valid_pose_case("case_0123456789ab"),
    ]));
}

#[test]
#[should_panic(expected = "traversal-free")]
fn manifest_validation_rejects_a_traversal_asset_path() {
    let mut case = valid_pose_case("case_0123456789ab");
    case.moving.file = "../scan.stl".into();
    validate_manifest(&manifest_with(vec![case]));
}

#[test]
#[should_panic(expected = "finite and positive")]
fn manifest_validation_rejects_a_non_positive_asset_scale() {
    let mut case = valid_pose_case("case_0123456789ab");
    case.fixed.scale_to_mm = 0.0;
    validate_manifest(&manifest_with(vec![case]));
}

#[test]
#[should_panic(expected = "3 to 128")]
fn manifest_validation_requires_three_independent_landmarks() {
    let mut case = valid_pose_case("case_0123456789ab");
    if let Expectation::Pose {
        control_landmarks, ..
    } = &mut case.expectation
    {
        control_landmarks.truncate(2);
    }
    validate_manifest(&manifest_with(vec![case]));
}

#[test]
#[should_panic(expected = "3 to 128")]
fn manifest_validation_rejects_more_than_128_landmarks() {
    let mut case = valid_pose_case("case_0123456789ab");
    if let Expectation::Pose {
        control_landmarks, ..
    } = &mut case.expectation
    {
        for _ in 0..126 {
            control_landmarks.push(ControlLandmark {
                moving_mm: [0.0, 0.0, 0.0],
                fixed_mm: [0.0, 0.0, 0.0],
            });
        }
    }
    validate_manifest(&manifest_with(vec![case]));
}

#[test]
#[should_panic(expected = "below verified")]
fn manifest_validation_caps_a_not_verified_ceiling_below_verified() {
    let mut case = valid_pose_case("case_0123456789ab");
    case.expectation = Expectation::NotVerified {
        maximum_confidence: ConfidenceSpec::Verified,
        required_reason: ExpectedReason::InsufficientSupport,
    };
    validate_manifest(&manifest_with(vec![case]));
}

#[test]
fn manifest_validation_accepts_a_not_verified_case_below_verified() {
    let mut case = valid_pose_case("case_0123456789ab");
    case.expectation = Expectation::NotVerified {
        maximum_confidence: ConfidenceSpec::Probable,
        required_reason: ExpectedReason::CloseRival,
    };
    validate_manifest(&manifest_with(vec![case]));
}

#[test]
#[should_panic(expected = "between 1 and 5")]
fn manifest_validation_rejects_top_k_above_five() {
    let mut case = valid_pose_case("case_0123456789ab");
    case.search.top_k = 6;
    validate_manifest(&manifest_with(vec![case]));
}

#[test]
#[should_panic(expected = "between 1 and 5")]
fn manifest_validation_rejects_top_k_zero() {
    let mut case = valid_pose_case("case_0123456789ab");
    case.search.top_k = 0;
    validate_manifest(&manifest_with(vec![case]));
}

#[test]
#[should_panic(expected = "minimum overlap bound must be between zero and one")]
fn manifest_validation_rejects_an_out_of_range_overlap_bound() {
    let mut case = valid_pose_case("case_0123456789ab");
    if let Expectation::Pose { quality, .. } = &mut case.expectation {
        quality.minimum_overlap_smaller = 1.5;
    }
    validate_manifest(&manifest_with(vec![case]));
}

#[test]
#[should_panic(expected = "minimum overlap bound must be between zero and one")]
fn manifest_validation_rejects_a_negative_overlap_bound() {
    let mut case = valid_pose_case("case_0123456789ab");
    if let Expectation::Pose { quality, .. } = &mut case.expectation {
        quality.minimum_overlap_smaller = -0.1;
    }
    validate_manifest(&manifest_with(vec![case]));
}

#[test]
fn reference_roi_region_policy_is_rejected() {
    assert!(serde_json::from_str::<RegionSpec>("\"reference_roi\"").is_err());
    assert!(serde_json::from_str::<RegionSpec>("\"all_eligible\"").is_ok());
}

#[test]
#[should_panic(expected = "maximum RMS bound must be finite and nonnegative")]
fn manifest_validation_rejects_a_negative_rms_bound() {
    let mut case = valid_pose_case("case_0123456789ab");
    if let Expectation::Pose { quality, .. } = &mut case.expectation {
        quality.maximum_rms_mm = -0.5;
    }
    validate_manifest(&manifest_with(vec![case]));
}

#[test]
#[should_panic(expected = "maximum p95 bound must be finite and nonnegative")]
fn manifest_validation_rejects_a_negative_p95_bound() {
    let mut case = valid_pose_case("case_0123456789ab");
    if let Expectation::Pose { quality, .. } = &mut case.expectation {
        quality.maximum_p95_mm = -0.5;
    }
    validate_manifest(&manifest_with(vec![case]));
}

#[test]
#[should_panic(expected = "rotation tolerance must be finite and nonnegative")]
fn manifest_validation_rejects_a_negative_rotation_tolerance() {
    let mut case = valid_pose_case("case_0123456789ab");
    if let Expectation::Pose {
        transform_tolerance, ..
    } = &mut case.expectation
    {
        transform_tolerance.rotation_deg = -1.0;
    }
    validate_manifest(&manifest_with(vec![case]));
}

#[test]
#[should_panic(expected = "translation tolerance must be finite and nonnegative")]
fn manifest_validation_rejects_a_negative_translation_tolerance() {
    let mut case = valid_pose_case("case_0123456789ab");
    if let Expectation::Pose {
        transform_tolerance, ..
    } = &mut case.expectation
    {
        transform_tolerance.translation_mm = -1.0;
    }
    validate_manifest(&manifest_with(vec![case]));
}

#[test]
#[should_panic(expected = "control landmark bound must be finite and nonnegative")]
fn manifest_validation_rejects_a_negative_landmark_error_bound() {
    let mut case = valid_pose_case("case_0123456789ab");
    if let Expectation::Pose {
        maximum_control_landmark_error_mm,
        ..
    } = &mut case.expectation
    {
        *maximum_control_landmark_error_mm = -1.0;
    }
    validate_manifest(&manifest_with(vec![case]));
}

#[test]
#[should_panic(expected = "wall_limit_ms must be positive")]
fn manifest_validation_rejects_a_zero_wall_limit() {
    let mut case = valid_pose_case("case_0123456789ab");
    case.search.wall_limit_ms = 0;
    validate_manifest(&manifest_with(vec![case]));
}

#[test]
#[should_panic(expected = "quaternion must be normalized")]
fn manifest_validation_rejects_a_non_unit_truth_quaternion() {
    let mut case = valid_pose_case("case_0123456789ab");
    if let Expectation::Pose { truth, .. } = &mut case.expectation {
        truth.rotation_xyzw[0] = 0.5;
    }
    validate_manifest(&manifest_with(vec![case]));
}

#[test]
fn asset_paths_must_be_relative_and_traversal_free() {
    assert!(valid_relative_file("arch/scan.stl"));
    assert!(valid_relative_file("a/b/c/scan.stl"));
    assert!(!valid_relative_file("/abs/scan.stl"));
    assert!(!valid_relative_file("../scan.stl"));
    assert!(!valid_relative_file("arch/../../scan.stl"));
    assert!(!valid_relative_file("./scan.stl"));
    assert!(!valid_relative_file("arch\\scan.stl"));
    assert!(!valid_relative_file("C:/scan.stl"));
    assert!(!valid_relative_file(""));
}

/// A private temporary directory removed when this guard drops.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let base = env::temp_dir().join(format!(
            "occluview-private-acceptance-{}-{nanos}",
            process::id(),
        ));
        for attempt in 0..1024_u32 {
            let candidate = if attempt == 0 {
                base.clone()
            } else {
                base.with_extension(format!("retry-{attempt}"))
            };
            match fs::create_dir(&candidate) {
                Ok(()) => return Self(candidate),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("cannot create a private fixture directory: {error}"),
            }
        }
        panic!("cannot create a unique private fixture directory");
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
#[should_panic(expected = "unavailable")]
fn a_missing_private_asset_fails_closed() {
    let root = TempDir::new();
    let asset = AssetSpec {
        file: "missing.stl".into(),
        scale_to_mm: 1.0,
    };
    let _ = resolve_asset(&root.0, &asset);
}

#[test]
#[cfg(unix)]
#[should_panic(expected = "cannot include symlinks")]
fn a_symlinked_private_asset_fails_closed() {
    let root = TempDir::new();
    let target = root.0.join("scan.stl");
    fs::write(&target, b"solid private\n").expect("fixture asset writes");
    std::os::unix::fs::symlink(&target, root.0.join("link.stl"))
        .expect("fixture symlink creates");
    let asset = AssetSpec {
        file: "link.stl".into(),
        scale_to_mm: 1.0,
    };
    let _ = resolve_asset(&root.0, &asset);
}

#[test]
#[should_panic(expected = "case asset is not a file")]
fn a_directory_private_asset_fails_closed() {
    let root = TempDir::new();
    let root_path = root.0.canonicalize().expect("fixture root canonicalizes");
    fs::create_dir(root_path.join("scan.stl")).expect("fixture directory creates");
    let asset = AssetSpec {
        file: "scan.stl".into(),
        scale_to_mm: 1.0,
    };
    let _ = resolve_asset(&root_path, &asset);
}
