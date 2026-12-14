//! Private-corpus acceptance, opt-in and ignored by default, together with the
//! manifest, path and receipt checks that run in every test run. The acceptance
//! contract is in `private-acceptance.md`.
#![allow(clippy::panic, clippy::expect_used)] // a failed acceptance run must stop the harness
#![allow(clippy::cast_possible_truncation)] // asset coordinates are narrowed to f32

use std::collections::HashSet;
use std::env;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use glam::{DAffine3, DQuat, DVec3};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use occluview_align::{
    search_alignment, AlignmentCandidate, AlignmentInput, AlignmentSearchResult,
    CancelFlag, CandidateEvidence, CandidateId, Completion, Confidence, EvidenceReason,
    InputCheck, MeshInput, Metric, NormalPolicy, PointPair, RefinementTermination,
    RegionPolicy, ResidualSummary, Rigid, SearchControl, SearchProfile, SearchProvenance,
    SearchSettings, SearchWork, Soup,
};
use occluview_formats::dispatch::read_file_bytes;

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

#[derive(Clone, Debug, Serialize)]
struct CaseResult {
    case_id: String,
    passed: bool,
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

fn confidence_rank(confidence: Confidence) -> u8 {
    match confidence {
        Confidence::Weak => 0,
        Confidence::Ambiguous => 1,
        Confidence::Probable => 2,
        Confidence::Verified => 3,
    }
}

fn candidate_outcomes(
    candidates: &[AlignmentCandidate],
) -> Vec<CandidateOutcome> {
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
fn not_verified_candidates_pass(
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

fn required_confidence(spec: ConfidenceSpec) -> Confidence {
    match spec {
        ConfidenceSpec::Weak => Confidence::Weak,
        ConfidenceSpec::Ambiguous => Confidence::Ambiguous,
        ConfidenceSpec::Probable => Confidence::Probable,
        ConfidenceSpec::Verified => Confidence::Verified,
    }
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
fn residual_numbers(
    metric: Metric<ResidualSummary>,
) -> (Option<f64>, Option<f64>) {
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

fn validate_id(id: &str) -> bool {
    let Some(suffix) = id.strip_prefix("case_") else {
        return false;
    };
    suffix.len() == 12
        && suffix
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn is_finite_nonnegative(value: f64) -> bool {
    value.is_finite() && value >= 0.0
}

fn validate_manifest(manifest: &Manifest) {
    assert_eq!(manifest.schema_version, 1, "unsupported private manifest schema");
    assert!(!manifest.cases.is_empty(), "private manifest contains no cases");
    let mut ids = HashSet::new();
    for case in &manifest.cases {
        assert!(validate_id(&case.id), "case ID must be a random case_<12 hex> token");
        assert!(ids.insert(&case.id), "private manifest contains a duplicate case ID");
        for asset in [&case.moving, &case.fixed] {
            assert!(
                valid_relative_file(&asset.file),
                "case asset path must be relative and traversal-free"
            );
            assert!(
                asset.scale_to_mm.is_finite() && asset.scale_to_mm > 0.0,
                "asset scale_to_mm must be finite and positive"
            );
        }
        assert!((1..=5).contains(&case.search.top_k), "search top_k must be between 1 and 5");
        assert!(case.search.wall_limit_ms > 0, "search wall_limit_ms must be positive");
        if let Expectation::Pose {
            truth,
            transform_tolerance,
            control_landmarks,
            maximum_control_landmark_error_mm,
            quality,
        } = &case.expectation
        {
            assert!(
                (3..=128).contains(&control_landmarks.len()),
                "pose cases require 3 to 128 independent control landmarks"
            );
            assert!(
                truth
                    .rotation_xyzw
                    .into_iter()
                    .chain(truth.translation_mm)
                    .all(f64::is_finite),
                "expected pose must be finite"
            );
            let quaternion = DQuat::from_xyzw(
                truth.rotation_xyzw[0],
                truth.rotation_xyzw[1],
                truth.rotation_xyzw[2],
                truth.rotation_xyzw[3],
            );
            assert!(
                (quaternion.length() - 1.0).abs() <= 1.0e-9,
                "expected pose quaternion must be normalized"
            );
            assert!(
                is_finite_nonnegative(transform_tolerance.rotation_deg),
                "rotation tolerance must be finite and nonnegative"
            );
            assert!(
                is_finite_nonnegative(transform_tolerance.translation_mm),
                "translation tolerance must be finite and nonnegative"
            );
            assert!(
                is_finite_nonnegative(*maximum_control_landmark_error_mm),
                "control landmark bound must be finite and nonnegative"
            );
            assert!(control_landmarks.iter().all(|landmark| {
                landmark.moving_mm.into_iter().chain(landmark.fixed_mm).all(f64::is_finite)
            }), "control landmarks must be finite");
            assert!(
                quality.minimum_overlap_smaller.is_finite()
                    && (0.0..=1.0).contains(&quality.minimum_overlap_smaller),
                "minimum overlap bound must be between zero and one"
            );
            assert!(
                is_finite_nonnegative(quality.maximum_rms_mm),
                "maximum RMS bound must be finite and nonnegative"
            );
            assert!(
                is_finite_nonnegative(quality.maximum_p95_mm),
                "maximum p95 bound must be finite and nonnegative"
            );
        }
        if let Expectation::NotVerified { maximum_confidence, .. } = &case.expectation {
            assert!(
                confidence_rank(required_confidence(*maximum_confidence))
                    < confidence_rank(Confidence::Verified),
                "not_verified case must cap confidence below verified"
            );
        }
    }
}

fn valid_relative_file(file: &str) -> bool {
    !file.is_empty()
        && !file.contains('\\')
        && !file.contains(':')
        && !Path::new(file).is_absolute()
        && Path::new(file)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

/// Canonical path of an asset below canonical `root`; panics on traversal, a
/// symlink component, an unreadable or missing file, or a path that is not a
/// regular file.
fn resolve_asset(root: &Path, asset: &AssetSpec) -> PathBuf {
    let mut candidate = root.to_path_buf();
    for component in Path::new(&asset.file).components() {
        let Component::Normal(part) = component else {
            panic!("case asset path must be relative and traversal-free");
        };
        candidate.push(part);
        let metadata = fs::symlink_metadata(&candidate)
            .unwrap_or_else(|_| panic!("case asset is unavailable"));
        assert!(!metadata.file_type().is_symlink(), "case asset path cannot include symlinks");
    }
    let canonical = candidate
        .canonicalize()
        .unwrap_or_else(|_| panic!("case asset is unavailable"));
    assert!(canonical.starts_with(root), "case asset resolves outside corpus root");
    assert!(canonical.is_file(), "case asset is not a file");
    canonical
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn hex_digest(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(char::from(HEX[usize::from(*byte >> 4)]));
        encoded.push(char::from(HEX[usize::from(*byte & 0x0f)]));
    }
    encoded
}

fn update_field(hasher: &mut Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_be_bytes());
    hasher.update(bytes);
}

/// Case ID, corpus-relative path, and file SHA-256, in that order.
type SourceRecord = (String, String, [u8; 32]);

/// Receipt digest over the manifest hash and each source record in manifest order.
/// `scripts/write-private-acceptance-receipt.py` rebuilds it from the same domain
/// tag, field order and length prefixes, so both encodings must stay identical.
fn corpus_digest(manifest_sha: &[u8; 32], entries: &[SourceRecord]) -> String {
    let mut hasher = Sha256::new();
    update_field(&mut hasher, b"occluview-private-acceptance-corpus-v1");
    update_field(&mut hasher, manifest_sha);
    for (case_id, private_relative_path, file_sha) in entries {
        update_field(&mut hasher, case_id.as_bytes());
        update_field(&mut hasher, private_relative_path.as_bytes());
        update_field(&mut hasher, file_sha);
    }
    hex_digest(&hasher.finalize())
}

struct LoadedGeometry {
    positions: Vec<f32>,
    indices: Vec<u32>,
    file_sha: [u8; 32],
}

/// Parse an asset, scale its vertices to millimeters, and hash the same bytes.
fn load_mesh(path: &Path, scale_to_mm: f64) -> LoadedGeometry {
    let file_bytes = read_file_bytes(path)
        .unwrap_or_else(|_| panic!("case asset could not be read"));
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
    let mut passed = result.completion == Completion::Complete
        && result.input_check == InputCheck::Complete;
    let mut rotation_error_deg = None;
    let mut translation_error_mm = None;
    let mut maximum_control_landmark_error_mm = None;
    let overlap_smaller = overlap_fraction(candidate.evidence.overlap_smaller);
    let (rms_mm, p95_mm) = residual_numbers(candidate.evidence.euclidean_mm);

    if let Expectation::Pose {
        truth,
        transform_tolerance,
        control_landmarks,
        maximum_control_landmark_error_mm: landmark_bound,
        quality,
    } = &case.expectation
    {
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
    }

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

fn rejection_result(case: &Case, result: &AlignmentSearchResult) -> CaseResult {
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

/// Receipt document shared by the progress and final writes.
fn receipt_document(
    manifest_sha: &[u8; 32],
    corpus_sha: Option<&str>,
    all_passed: bool,
    cases: &[CaseResult],
) -> serde_json::Value {
    json!({
        "schema_version": 1,
        "manifest_sha256": hex_digest(manifest_sha),
        "corpus_sha256": corpus_sha,
        "all_passed": all_passed,
        "cases": cases,
    })
}

/// Write the partial receipt after one case: no corpus digest and
/// `all_passed` false until the run completes.
fn write_progress(path: &Path, manifest_sha: &[u8; 32], cases: &[CaseResult]) {
    let document = receipt_document(manifest_sha, None, false, cases);
    let bytes = serde_json::to_vec_pretty(&document).expect("acceptance results serialize");
    fs::write(path, bytes).expect("acceptance progress writes");
}

/// Run one manifest case; return its receipt row and the two source records.
fn run_case(case: &Case, corpus_root: &Path) -> (CaseResult, Vec<SourceRecord>) {
    let moving_path = resolve_asset(corpus_root, &case.moving);
    let fixed_path = resolve_asset(corpus_root, &case.fixed);
    let moving_geometry = load_mesh(&moving_path, case.moving.scale_to_mm);
    let fixed_geometry = load_mesh(&fixed_path, case.fixed.scale_to_mm);
    let records = vec![
        (case.id.clone(), case.moving.file.clone(), moving_geometry.file_sha),
        (case.id.clone(), case.fixed.file.clone(), fixed_geometry.file_sha),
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
    assert!(!result.candidates.is_empty(), "case {} returned no candidates", case.id);
    let case_result = match &case.expectation {
        Expectation::Pose { .. } => pose_result(case, &result),
        Expectation::NotVerified { .. } => rejection_result(case, &result),
    };
    (case_result, records)
}

fn verify_corpus_unchanged(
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

    // With the rival capped at `Ambiguous`, every candidate meets the ceiling.
    result.candidates[1].confidence = Confidence::Ambiguous;
    assert!(not_verified_candidates_pass(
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
#[should_panic(expected = "between 1 and 5")]
fn manifest_validation_rejects_top_k_above_five() {
    let mut case = valid_pose_case("case_0123456789ab");
    case.search.top_k = 6;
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
