#![allow(
    clippy::float_cmp,
    reason = "tip falloff tests compare exact expected weights"
)]
use super::*;

#[test]
fn knife_with_overflowing_axis_length_uses_ball_fallback() {
    let offset = DVec3::X;
    let radius = 4.0;
    let expected = ball_weight(offset.length(), radius * KNIFE_CROSS_RADIUS_SHARE.sqrt());
    let actual = knife_weight(offset, Some(DVec3::splat(1.0e308)), radius);
    assert!(
        (actual - expected).abs() < 1.0e-12,
        "{actual} != {expected}"
    );
}

#[test]
fn tip_weights_are_full_at_the_center_and_zero_at_or_beyond_the_radius() {
    let close = |actual: f64, expected: f64| (actual - expected).abs() < 1.0e-12;
    assert!(close(ball_weight(0.0, 2.0), 1.0));
    assert!(close(ball_weight(2.0, 2.0), 0.0));
    assert!(close(ball_weight(2.5, 2.0), 0.0));
    assert!(close(ball_weight(f64::NAN, 2.0), 0.0));
    assert!(close(ball_weight(-1.0, 2.0), 0.0));
    assert!(close(ball_weight(0.0, f64::INFINITY), 0.0));
    assert!(close(cylinder_weight(0.0, 2.0), 1.0));
    assert!(close(cylinder_weight(2.0 * CYLINDER_PLATEAU, 2.0), 1.0));
    assert!(close(cylinder_weight(2.0, 2.0), 0.0));
    assert!(close(cylinder_weight(-1.0, 2.0), 0.0));
}

#[test]
fn tip_weights_are_zero_for_a_non_positive_or_non_finite_radius() {
    assert_eq!(ball_weight(0.0, 0.0), 0.0);
    assert_eq!(ball_weight(0.0, -1.0), 0.0);
    assert_eq!(cylinder_weight(0.0, 0.0), 0.0);
    assert_eq!(cylinder_weight(0.0, -1.0), 0.0);
    assert_eq!(cylinder_weight(0.0, f64::INFINITY), 0.0);
    assert_eq!(knife_weight(DVec3::ZERO, None, 0.0), 0.0);
    assert_eq!(knife_weight(DVec3::X, Some(DVec3::X), -2.0), 0.0);
    assert_eq!(knife_weight(DVec3::ZERO, None, f64::INFINITY), 0.0);
    assert_eq!(knife_weight(DVec3::X, Some(DVec3::X), f64::INFINITY), 0.0);
    assert_eq!(
        stamp_weight(TipStamp::Cylinder, DVec3::ZERO, 0.0, None, -1.0),
        0.0
    );
}

#[test]
fn knife_weight_fades_by_axis_and_transverse_semi_axis() {
    let radius = 2.0;
    let axis = Some(DVec3::X);
    let close = |actual: f64, expected: f64| (actual - expected).abs() < 1.0e-12;
    assert!(close(
        knife_weight(DVec3::X * radius * 0.5, axis, radius),
        0.25
    ));
    assert!(close(
        knife_weight(
            DVec3::Y * radius * KNIFE_CROSS_RADIUS_SHARE * 0.5,
            axis,
            radius
        ),
        0.25
    ));
    assert!(close(
        knife_weight(DVec3::Y * radius * KNIFE_CROSS_RADIUS_SHARE, axis, radius),
        0.0
    ));
    assert!(close(knife_weight(DVec3::X * radius, axis, radius), 0.0));
}

#[test]
fn knife_weight_without_a_usable_axis_uses_the_equal_area_ball() {
    let radius = 2.0;
    let offset = DVec3::new(0.5, 0.0, 0.0);
    let expected = ball_weight(offset.length(), radius * KNIFE_CROSS_RADIUS_SHARE.sqrt());
    let close = |actual: f64| (actual - expected).abs() < 1.0e-12;
    assert!(close(knife_weight(offset, None, radius)));
    assert!(close(knife_weight(offset, Some(DVec3::ZERO), radius)));
    assert!(close(knife_weight(
        offset,
        Some(DVec3::new(f64::NAN, 0.0, 0.0)),
        radius
    )));
    assert!(close(knife_weight(
        offset,
        Some(DVec3::X * (KNIFE_AXIS_MIN_LENGTH * 0.5)),
        radius
    )));
    assert!(close(knife_weight(
        offset,
        Some(DVec3::new(f64::INFINITY, 0.0, 0.0)),
        radius
    )));
}

#[test]
fn knife_weight_with_non_finite_offset_is_zero() {
    assert_eq!(knife_weight(DVec3::splat(f64::NAN), None, 2.0), 0.0);
    assert_eq!(
        knife_weight(DVec3::new(f64::INFINITY, 0.0, 0.0), Some(DVec3::X), 2.0),
        0.0
    );
}

#[test]
fn stamp_weight_dispatches_to_the_selected_tip() {
    let offset = DVec3::new(0.3, 0.2, 0.1);
    let radius = 1.0;
    let axis = Some(DVec3::X);
    let distance = offset.length();
    let close = |actual: f64, expected: f64| (actual - expected).abs() < 1.0e-12;
    assert!(close(
        stamp_weight(TipStamp::Ball, offset, distance, axis, radius),
        ball_weight(distance, radius)
    ));
    assert!(close(
        stamp_weight(TipStamp::Knife, offset, distance, axis, radius),
        knife_weight(offset, axis, radius)
    ));
    assert!(close(
        stamp_weight(TipStamp::Cylinder, offset, distance, axis, radius),
        cylinder_weight(distance, radius)
    ));
}

#[test]
fn cylinder_weight_reaches_half_weight_at_the_shoulder_midpoint() {
    let radius = 2.0;
    let middle = f64::midpoint(radius * CYLINDER_PLATEAU, radius);
    assert!((cylinder_weight(middle, radius) - 0.5).abs() < 1.0e-12);
    assert_eq!(cylinder_weight(f64::NAN, radius), 0.0);
    assert_eq!(cylinder_weight(radius, f64::NAN), 0.0);
}

#[test]
fn from_u32_decodes_every_tip_discriminant() {
    assert_eq!(
        TipStamp::from_u32(TipStamp::Ball as u32),
        Some(TipStamp::Ball)
    );
    assert_eq!(
        TipStamp::from_u32(TipStamp::Knife as u32),
        Some(TipStamp::Knife)
    );
    assert_eq!(
        TipStamp::from_u32(TipStamp::Cylinder as u32),
        Some(TipStamp::Cylinder)
    );
    assert_eq!(TipStamp::Ball as u32, 0);
    assert_eq!(TipStamp::Knife as u32, 1);
    assert_eq!(TipStamp::Cylinder as u32, 2);
    assert_eq!(TipStamp::from_u32(3), None);
    assert_eq!(TipStamp::from_u32(u32::MAX), None);
}
