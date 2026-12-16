//! Private-acceptance manifest schema, validation, and asset path resolution.

use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use glam::DQuat;
use serde::Deserialize;

use occluview_align::Confidence;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Manifest {
    pub(super) schema_version: u32,
    pub(super) cases: Vec<Case>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Case {
    pub(super) id: String,
    pub(super) moving: AssetSpec,
    pub(super) fixed: AssetSpec,
    pub(super) search: SearchSpec,
    pub(super) expectation: Expectation,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AssetSpec {
    pub(super) file: String,
    pub(super) scale_to_mm: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SearchSpec {
    pub(super) normal_policy: NormalPolicySpec,
    pub(super) profile: ProfileSpec,
    pub(super) top_k: usize,
    pub(super) reference_regions: RegionSpec,
    pub(super) wall_limit_ms: u64,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum NormalPolicySpec {
    Match,
    Opposed,
    Unsigned,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ProfileSpec {
    Standard,
    Local,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum RegionSpec {
    AllEligible,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Expectation {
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
pub(super) struct TruthPose {
    pub(super) rotation_xyzw: [f64; 4],
    pub(super) translation_mm: [f64; 3],
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TransformTolerance {
    pub(super) rotation_deg: f64,
    pub(super) translation_mm: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ControlLandmark {
    pub(super) moving_mm: [f64; 3],
    pub(super) fixed_mm: [f64; 3],
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PoseQualityBounds {
    pub(super) minimum_confidence: ConfidenceSpec,
    pub(super) minimum_overlap_smaller: f64,
    pub(super) maximum_rms_mm: f64,
    pub(super) maximum_p95_mm: f64,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ConfidenceSpec {
    Weak,
    Ambiguous,
    Probable,
    Verified,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ExpectedReason {
    InsufficientSupport,
    UnobservableMotion,
    CloseRival,
    PolicyConflict,
    SuspectedUnitsOrDeformation,
    MissingNormals,
    UniquenessNotEstablished,
    InvalidTopology,
}

pub(super) fn confidence_rank(confidence: Confidence) -> u8 {
    match confidence {
        Confidence::Weak => 0,
        Confidence::Ambiguous => 1,
        Confidence::Probable => 2,
        Confidence::Verified => 3,
    }
}

pub(super) fn required_confidence(spec: ConfidenceSpec) -> Confidence {
    match spec {
        ConfidenceSpec::Weak => Confidence::Weak,
        ConfidenceSpec::Ambiguous => Confidence::Ambiguous,
        ConfidenceSpec::Probable => Confidence::Probable,
        ConfidenceSpec::Verified => Confidence::Verified,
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

pub(super) fn validate_manifest(manifest: &Manifest) {
    assert_eq!(
        manifest.schema_version, 1,
        "unsupported private manifest schema"
    );
    assert!(
        !manifest.cases.is_empty(),
        "private manifest contains no cases"
    );
    let mut ids = HashSet::new();
    for case in &manifest.cases {
        assert!(
            validate_id(&case.id),
            "case ID must be a random case_<12 hex> token"
        );
        assert!(
            ids.insert(&case.id),
            "private manifest contains a duplicate case ID"
        );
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
        assert!(
            (1..=5).contains(&case.search.top_k),
            "search top_k must be between 1 and 5"
        );
        assert!(
            case.search.wall_limit_ms > 0,
            "search wall_limit_ms must be positive"
        );
        validate_pose_expectation(&case.expectation);
        if let Expectation::NotVerified {
            maximum_confidence, ..
        } = &case.expectation
        {
            assert!(
                confidence_rank(required_confidence(*maximum_confidence))
                    < confidence_rank(Confidence::Verified),
                "not_verified case must cap confidence below verified"
            );
        }
    }
}

fn validate_pose_expectation(expectation: &Expectation) {
    let Expectation::Pose {
        truth,
        transform_tolerance,
        control_landmarks,
        maximum_control_landmark_error_mm,
        quality,
    } = expectation
    else {
        return;
    };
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
    assert!(
        control_landmarks.iter().all(|landmark| {
            landmark
                .moving_mm
                .into_iter()
                .chain(landmark.fixed_mm)
                .all(f64::is_finite)
        }),
        "control landmarks must be finite"
    );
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

pub(super) fn valid_relative_file(file: &str) -> bool {
    !file.is_empty()
        && !file.contains('\\')
        && !file.contains(':')
        && !Path::new(file).is_absolute()
        && Path::new(file)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

/// Canonical path of an asset below canonical `root`; panics on traversal, a symlink
/// component, a missing file, or a non-file.
pub(super) fn resolve_asset(root: &Path, asset: &AssetSpec) -> PathBuf {
    let mut candidate = root.to_path_buf();
    for component in Path::new(&asset.file).components() {
        let Component::Normal(part) = component else {
            panic!("case asset path must be relative and traversal-free");
        };
        candidate.push(part);
        let metadata = fs::symlink_metadata(&candidate)
            .unwrap_or_else(|_| panic!("case asset is unavailable"));
        assert!(
            !metadata.file_type().is_symlink(),
            "case asset path cannot include symlinks"
        );
    }
    let canonical = candidate
        .canonicalize()
        .unwrap_or_else(|_| panic!("case asset is unavailable"));
    assert!(
        canonical.starts_with(root),
        "case asset resolves outside corpus root"
    );
    assert!(canonical.is_file(), "case asset is not a file");
    canonical
}
