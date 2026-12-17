//! Manifest, path and asset validation tests for private acceptance.

use super::*;

/// A valid pose case; each validation test breaks exactly one field.
pub(super) fn valid_pose_case(id: &str) -> Case {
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

pub(super) fn manifest_with(cases: Vec<Case>) -> Manifest {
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
    let error =
        serde_json::from_str::<Manifest>(r#"{"schema_version":1,"cases":[],"unexpected":true}"#);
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
        transform_tolerance,
        ..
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
        transform_tolerance,
        ..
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
pub(super) struct TempDir(pub(super) PathBuf);

impl TempDir {
    pub(super) fn new() -> Self {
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
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("cannot create a private fixture directory: {error}"),
            }
        }
        panic!("cannot create a unique private fixture directory");
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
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
#[should_panic(expected = "relative and traversal-free")]
fn a_traversal_private_asset_fails_closed() {
    let root = TempDir::new();
    let asset = AssetSpec {
        file: "../scan.stl".into(),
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
    std::os::unix::fs::symlink(&target, root.0.join("link.stl")).expect("fixture symlink creates");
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
