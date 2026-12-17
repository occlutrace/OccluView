use glam::{Affine3A, Vec3};
use occluview_core::Aabb;

use super::transformed_bbox;

/// Translation along x used by the empty-box test.
const TEST_TRANSLATION_X: f32 = 5.0;
/// Tolerance for comparing rotated box bounds.
const BOUNDS_TOLERANCE: f32 = 1e-6;

#[test]
fn an_empty_box_stays_empty() {
    assert_eq!(
        transformed_bbox(
            Aabb::EMPTY,
            Affine3A::from_translation(Vec3::new(TEST_TRANSLATION_X, -2.0, 0.5))
        ),
        Aabb::EMPTY
    );
}

#[test]
fn a_diagonal_rotation_expands_the_box_to_hold_every_corner() {
    let unit = Aabb::from_min_max(Vec3::splat(-1.0), Vec3::splat(1.0));

    let rotated = transformed_bbox(unit, Affine3A::from_rotation_z(std::f32::consts::FRAC_PI_4));

    let reach = 2.0_f32.sqrt();
    let tolerance = BOUNDS_TOLERANCE;
    for (actual, expected) in [
        (rotated.min.x, -reach),
        (rotated.max.x, reach),
        (rotated.min.y, -reach),
        (rotated.max.y, reach),
        (rotated.min.z, -1.0),
        (rotated.max.z, 1.0),
    ] {
        assert!(
            (actual - expected).abs() <= tolerance,
            "expected {expected}, got {actual}"
        );
    }
}
