#![expect(
    clippy::float_cmp,
    reason = "Scale tests assert exact identity and fallback values."
)]
use glam::{Affine3A, Mat3A, Quat, Vec3, Vec3A};

use super::*;

#[test]
fn mean_uniform_scale_reads_a_rigid_transform_as_one() {
    let rigid =
        Affine3A::from_rotation_translation(Quat::from_rotation_y(0.7), Vec3::new(3.0, -2.0, 9.0));
    assert!((mean_uniform_scale(&rigid) - 1.0).abs() < 1e-5);
}

#[test]
fn mean_uniform_scale_survives_a_degenerate_transform() {
    assert_eq!(mean_uniform_scale(&Affine3A::from_scale(Vec3::ZERO)), 1.0);
}

#[test]
fn sculpt_accepts_only_a_positive_orthogonal_uniform_scale() {
    let rigid =
        Affine3A::from_rotation_translation(Quat::from_rotation_z(0.4), Vec3::new(1.0, 2.0, 3.0));
    assert!(uniform_scale_factor(&rigid).is_some());
    assert!(uniform_scale_factor(&Affine3A::from_scale(Vec3::new(1.0, 2.0, 1.0))).is_none());
    assert!(uniform_scale_factor(&Affine3A::from_scale(Vec3::new(-1.0, -1.0, -1.0))).is_none());
}

#[test]
fn a_sheared_transform_is_rejected_even_with_equal_axis_lengths() {
    let sheared = Mat3A::from_cols(Vec3A::X, Vec3A::new(0.5, 0.866_025_4, 0.0), Vec3A::Z);
    let transform = Affine3A {
        matrix3: sheared,
        translation: Vec3A::ZERO,
    };
    assert!(uniform_scale_factor(&transform).is_none());
}

#[test]
fn sculpt_accepts_small_positive_uniform_scales() {
    for scale in [0.001_f32, 0.01, 0.1] {
        let transform = Affine3A::from_scale(Vec3::splat(scale));
        let actual = uniform_scale_factor(&transform)
            .expect("a finite positive uniform scale has a valid scalar brush metric");
        assert!((actual - scale).abs() <= f32::EPSILON * scale);
        assert!(transform.inverse().is_finite());
    }
}

#[test]
fn non_finite_scales_are_rejected() {
    assert!(uniform_scale_factor(&Affine3A::from_scale(Vec3::splat(f32::NAN))).is_none());
    assert!(
        uniform_scale_factor(&Affine3A::from_scale(Vec3::new(f32::INFINITY, 1.0, 1.0))).is_none()
    );
}

#[test]
fn a_non_finite_translation_is_rejected() {
    for translation in [
        Vec3A::splat(f32::NAN),
        Vec3A::new(f32::INFINITY, 0.0, 0.0),
        Vec3A::new(0.0, f32::NEG_INFINITY, 0.0),
    ] {
        let transform = Affine3A {
            matrix3: Mat3A::IDENTITY,
            translation,
        };
        assert!(
            uniform_scale_factor(&transform).is_none(),
            "a non-finite translation is not a usable sculpt transform"
        );
    }
}

#[test]
fn a_transform_whose_inverse_overflows_is_rejected() {
    let mut transform = Affine3A::from_scale(Vec3::splat(1.0e-3));
    transform.translation = Vec3A::splat(f32::MAX);
    assert!(!transform.inverse().is_finite());
    assert!(
        uniform_scale_factor(&transform).is_none(),
        "a brush transform must have a finite world-to-local inverse"
    );
}

#[test]
fn mean_uniform_scale_defaults_to_one_for_a_non_finite_transform() {
    assert_eq!(
        mean_uniform_scale(&Affine3A::from_scale(Vec3::splat(f32::NAN))),
        1.0
    );
}
