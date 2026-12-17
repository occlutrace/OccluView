use super::triangle_quality_3d;
use glam::DVec3;

#[test]
fn triangle_quality_is_zero_for_non_finite_or_overflowing_points() {
    let equilateral = DVec3::new(0.5, 0.75_f64.sqrt(), 0.0);
    assert!(triangle_quality_3d(DVec3::ZERO, DVec3::X, equilateral) > 0.999);
    assert_eq!(
        triangle_quality_3d(DVec3::new(f64::NAN, 0.0, 0.0), DVec3::X, DVec3::Y),
        0.0
    );
    assert_eq!(
        triangle_quality_3d(DVec3::ZERO, DVec3::splat(f64::MAX), DVec3::splat(0.5)),
        0.0
    );
}
