#![expect(clippy::expect_used, reason = "Tests expect live scenes and scene lookups.")]

use std::sync::Arc;

use glam::{Affine3A, DQuat, DVec3};

use occluview_align::{FitRejection, Rigid, MAX_PAIRS};
use occluview_core::{Mesh, SceneMesh};

use crate::align::worker::AlignFailure;
use crate::app::app_test_support::{named_scene, push_named_layer, test_app};

use super::{align_failure_parts, change_affects_pair, fit_rejection_parts};

#[test]
fn typed_failures_resolve_to_their_catalog_keys() {
    let cases = [
        (
            AlignFailure::FixedSurfaceMissing,
            "align-fail-no-surface-fixed",
        ),
        (
            AlignFailure::MeasurementUnavailable,
            "align-fail-recolor",
        ),
        (
            AlignFailure::MeasurementUnobservable,
            "align-fail-unobservable",
        ),
        (
            AlignFailure::MovingSurfaceMissing,
            "align-fail-no-surface-moving",
        ),
        (
            AlignFailure::Fit(FitRejection::NonFinite),
            "align-reject-nonfinite",
        ),
    ];
    for (failure, key) in cases {
        assert_eq!(align_failure_parts(failure).0.as_str(), key);
    }
    for (reason, key) in [
        (
            FitRejection::TooManyPairs {
                have: 129,
                max: MAX_PAIRS,
            },
            "align-reject-toomany",
        ),
        (
            FitRejection::TooFewPairs { have: 2, need: 3 },
            "align-reject-toofew",
        ),
        (
            FitRejection::Unpaired {
                moving: 4,
                fixed: 5,
            },
            "align-reject-unpaired",
        ),
        (
            FitRejection::Degenerate {
                weak_axes: [false; 3],
            },
            "align-reject-degenerate-plain",
        ),
        (
            FitRejection::Degenerate {
                weak_axes: [true, false, true],
            },
            "align-reject-degenerate-plain",
        ),
        (
            FitRejection::UnitMismatch { ratio: 2.5 },
            "align-reject-unit",
        ),
        (
            FitRejection::Apart {
                separation: 12.0,
                allowed: 3.0,
            },
            "align-reject-apart",
        ),
        (
            FitRejection::NonFinite,
            "align-reject-nonfinite",
        ),
        (
            FitRejection::Inconsistent { error_mm: 1.5 },
            "align-reject-inconsistent",
        ),
    ] {
        assert_eq!(fit_rejection_parts(reason).0.as_str(), key);
    }
}

#[test]
fn a_committed_pose_is_applied_undoable_and_unsaved_work() {
    let mut app = test_app("commit-align-pose");
    let mut scene = named_scene("lower", 0.0);
    let moving_id = push_named_layer(&mut scene, "upper", 5.0);
    let fixed_id = scene.meshes()[0].id();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    app.workspace.scenes[0].tools.align.tool.arm();
    app.workspace.scenes[0]
        .tools
        .align
        .tool
        .imply_pair(&[moving_id, fixed_id]);

    assert!(
        app.active_context()
            .expect("live test scene")
            .current_fit_key()
            .is_some(),
        "the fixture names two distinct live layers"
    );
    let pose = Rigid::new(DQuat::IDENTITY, DVec3::new(1.5, -2.0, 0.25));
    assert!(
        app.active_context()
            .expect("live test scene")
            .commit_align_affine(pose.to_affine()),
        "a fit on a live scene commits"
    );

    let moved = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()[1]
        .transform;
    assert_eq!(moved, pose.to_affine(), "the pose reaches the live scene");
    assert!(
        app.workspace.scenes[0].document.has_unsaved_mesh_edits(),
        "the close guard must see the alignment, or it is lost without asking"
    );

    app.active_context()
        .expect("live test scene")
        .apply_history_navigation_now(false, &egui::Context::default());
    assert_eq!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()[1]
            .transform,
        Affine3A::IDENTITY,
        "Ctrl+Z returns the scan to where it was"
    );
}

#[test]
fn change_invalidation_is_scoped_to_the_selected_pair() {
    let moving = SceneMesh::new(Mesh::empty()).id();
    let fixed = SceneMesh::new(Mesh::empty()).id();
    let unrelated = SceneMesh::new(Mesh::empty()).id();

    assert!(change_affects_pair(Some(moving), Some(fixed), &[moving]));
    assert!(change_affects_pair(Some(moving), Some(fixed), &[fixed]));
    assert!(!change_affects_pair(
        Some(moving),
        Some(fixed),
        &[unrelated]
    ));
    assert!(!change_affects_pair(None, None, &[]));
}
