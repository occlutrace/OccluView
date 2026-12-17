use std::time::Duration;

use glam::{DAffine3, DQuat, DVec3};

use occluview_geometry::surface::{CancelFlag, Soup};

use super::{canonical_seed, search_alignment};
use crate::{
    AlignmentInput, Completion, EvidenceReason, InputCheck, MeshInput, PointPair, Rigid,
    SearchControl, SearchSettings,
};

#[test]
fn canonical_seed_returns_a_non_finite_rotation_unchanged() {
    for rotation in [
        DQuat::from_xyzw(f64::NAN, 0., 0., 1.),
        DQuat::from_array([f64::NAN; 4]),
    ] {
        let seed = Rigid {
            rotation,
            translation: DVec3::ZERO,
        };
        let mut reasons = Vec::new();
        let canonical = canonical_seed(seed, &mut reasons);
        assert_eq!(
            canonical.rotation.to_array().map(f64::to_bits),
            seed.rotation.to_array().map(f64::to_bits)
        );
        assert!(reasons.is_empty());
    }
}

#[test]
fn a_zero_seed_rotation_reports_invalid_seed_and_keeps_translation() {
    let seed = Rigid {
        rotation: DQuat::from_array([0., 0., 0., 0.]),
        translation: DVec3::new(1., 2., 3.),
    };
    let mut reasons = Vec::new();
    let canonical = canonical_seed(seed, &mut reasons);
    assert_eq!(reasons, vec![EvidenceReason::InvalidSeed]);
    assert_eq!(canonical.rotation, DQuat::IDENTITY);
    assert_eq!(canonical.translation, seed.translation);
}

#[test]
fn canonical_seed_normalizes_and_orients_the_rotation_and_keeps_the_translation() {
    let translation = DVec3::new(4., -5., 6.);
    let negative = Rigid {
        rotation: DQuat::from_xyzw(0., 0., 0., -2.),
        translation,
    };
    let mut reasons = Vec::new();
    let canonical = canonical_seed(negative, &mut reasons);
    let q = canonical.rotation.to_array();
    assert!((q[3] - 1.0).abs() < 1e-12, "{q:?}");
    assert!(q[..3].iter().all(|value| value.abs() < 1e-12), "{q:?}");
    assert_eq!(canonical.translation, translation);
    assert!(reasons.is_empty());
    let quarter_turn = Rigid {
        rotation: DQuat::from_xyzw(0., 0., -3., 0.),
        translation,
    };
    let canonical = canonical_seed(quarter_turn, &mut reasons);
    let q = canonical.rotation.to_array();
    assert!((q[2] - 1.0).abs() < 1e-12, "{q:?}");
    assert!(q[..2].iter().all(|value| value.abs() < 1e-12), "{q:?}");
    assert!(q[3].abs() < 1e-12, "{q:?}");
    assert_eq!(canonical.translation, translation);
    assert!(reasons.is_empty());
}

#[test]
fn a_search_stopped_before_validation_returns_a_finite_start_pose() {
    let positions = [0., 0., 0., 1., 0., 0., 0., 1., 0.];
    let indices = [0, 1, 2];
    let soup = Soup {
        positions: &positions,
        indices: &indices,
        mask: None,
    };
    let mesh = MeshInput {
        soup,
        world_from_local: DAffine3::IDENTITY,
        revision: 0,
    };
    let seeds = [Rigid::new(DQuat::IDENTITY, DVec3::new(f64::NAN, 0.0, 0.0))];
    let input = AlignmentInput {
        moving: mesh,
        fixed: mesh,
        landmarks: &[],
        seeds: &seeds,
    };
    let result = search_alignment(
        &input,
        &SearchSettings::default(),
        &SearchControl::new(CancelFlag::new(), Duration::ZERO),
    )
    .unwrap();
    assert_eq!(result.completion, Completion::Deadline);
    assert!(matches!(
        result.input_check,
        InputCheck::Partial { checked: 0, .. }
    ));
    assert_eq!(result.candidates[0].pose, Rigid::IDENTITY);
}

#[test]
fn a_non_finite_scalar_in_a_later_seed_reports_its_field_index() {
    let positions = [0., 0., 0., 1., 0., 0., 0., 1., 0.];
    let indices = [0, 1, 2];
    let soup = Soup {
        positions: &positions,
        indices: &indices,
        mask: None,
    };
    let mesh = MeshInput {
        soup,
        world_from_local: DAffine3::IDENTITY,
        revision: 0,
    };
    let seeds = [
        Rigid::IDENTITY,
        Rigid::new(DQuat::IDENTITY, DVec3::new(f64::NAN, 0., 0.)),
    ];
    let input = AlignmentInput {
        moving: mesh,
        fixed: mesh,
        landmarks: &[],
        seeds: &seeds,
    };
    assert_eq!(
        search_alignment(
            &input,
            &SearchSettings::default(),
            &SearchControl::default()
        ),
        Err(crate::AlignmentInputError::NonFinite {
            field: crate::InputField::SeedTranslation,
            index: 3,
        })
    );
}

#[test]
fn invalid_triangle_ids_are_reported_when_no_surface_is_usable() {
    let positions = [0., 0., 0., 1., 0., 0., 0., 1., 0.];
    let indices = [0, u32::MAX, 2];
    let soup = Soup {
        positions: &positions,
        indices: &indices,
        mask: None,
    };
    let mesh = MeshInput {
        soup,
        world_from_local: DAffine3::IDENTITY,
        revision: 0,
    };
    let input = AlignmentInput {
        moving: mesh,
        fixed: mesh,
        landmarks: &[],
        seeds: &[],
    };
    let result = search_alignment(
        &input,
        &SearchSettings::default(),
        &SearchControl::default(),
    )
    .unwrap();
    assert_eq!(result.completion, Completion::NoUsableSurface);
    assert!(
        result.candidates[0]
            .reasons
            .contains(&EvidenceReason::InvalidTopology)
    );
}

#[test]
fn landmark_normal_offsets_skip_landmarks_without_normals() {
    let positions = [0., 0., 0., 1., 0., 0., 0., 1., 0.];
    let indices = [0, 1, 2];
    let soup = Soup {
        positions: &positions,
        indices: &indices,
        mask: None,
    };
    let mesh = MeshInput {
        soup,
        world_from_local: DAffine3::IDENTITY,
        revision: 0,
    };
    let mut bad_moving = DVec3::Z;
    bad_moving.x = f64::NAN;
    let mut bad_fixed = DVec3::Z;
    bad_fixed.y = f64::NAN;
    let pairs = [
        PointPair {
            moving_local: DVec3::ZERO,
            fixed_local: DVec3::ZERO,
            normals_local: None,
        },
        PointPair {
            moving_local: DVec3::ZERO,
            fixed_local: DVec3::ZERO,
            normals_local: Some([bad_moving, DVec3::Z]),
        },
        PointPair {
            moving_local: DVec3::ZERO,
            fixed_local: DVec3::ZERO,
            normals_local: Some([DVec3::Z, bad_fixed]),
        },
    ];
    let input = AlignmentInput {
        moving: mesh,
        fixed: mesh,
        landmarks: &pairs,
        seeds: &[],
    };
    assert_eq!(
        search_alignment(
            &input,
            &SearchSettings::default(),
            &SearchControl::default()
        ),
        Err(crate::AlignmentInputError::NonFinite {
            field: crate::InputField::LandmarkNormals,
            index: 0,
        })
    );
    let skipped = [pairs[0], pairs[2]];
    let input = AlignmentInput {
        landmarks: &skipped,
        ..input
    };
    assert_eq!(
        search_alignment(
            &input,
            &SearchSettings::default(),
            &SearchControl::default()
        ),
        Err(crate::AlignmentInputError::NonFinite {
            field: crate::InputField::LandmarkNormals,
            index: 4,
        })
    );
}
