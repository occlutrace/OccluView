//! Sculpt tip kinds and their falloff weights, dimensionless in `[0, 1]` and zero at
//! or beyond the tip radius. `sculpt_field.wgsl` evaluates the same profiles.

use glam::DVec3;

/// Falloff profile of a sculpt tip; the `u32` discriminants are shader tip codes.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TipStamp {
    /// Spherical falloff; the default tip.
    Ball = 0,
    /// Narrow, travel-aligned edge with a blended transverse shoulder.
    Knife = 1,
    /// Flat core with a smooth shoulder to the radius.
    Cylinder = 2,
}

impl TipStamp {
    /// Decode a `u32` tip code; `None` when no tip uses that code.
    #[must_use]
    pub const fn from_u32(value: u32) -> Option<Self> {
        match value {
            0 => Some(Self::Ball),
            1 => Some(Self::Knife),
            2 => Some(Self::Cylinder),
            _ => None,
        }
    }
}

/// Full-weight share of the cylinder radius.
pub const CYLINDER_PLATEAU: f64 = 0.8;

/// Transverse semi-axis of the knife ellipse as a share of the tip radius.
pub const KNIFE_CROSS_RADIUS_SHARE: f64 = 0.55;

/// Axis length at or below which the knife falls back to a ball.
pub const KNIFE_AXIS_MIN_LENGTH: f64 = 1e-12;

/// Ball falloff `(1 - distance_mm / radius_mm)^2` clamped to `[0, 1]`; zero at or
/// beyond the radius, for a negative or non-finite distance, or on a bad radius.
#[must_use]
pub fn ball_weight(distance_mm: f64, radius_mm: f64) -> f64 {
    if distance_mm >= radius_mm
        || distance_mm < 0.0
        || radius_mm <= 0.0
        || !distance_mm.is_finite()
        || !radius_mm.is_finite()
    {
        return 0.0;
    }
    let t = (1.0 - distance_mm / radius_mm).clamp(0.0, 1.0);
    t * t
}

/// Oriented knife falloff; zero on bad input or beyond the elliptic radius, falling
/// back to an equal-area ball without a usable axis.
#[must_use]
pub fn knife_weight(offset: DVec3, axis: Option<DVec3>, radius_mm: f64) -> f64 {
    if !offset.is_finite() {
        return 0.0;
    }
    let Some(axis) =
        axis.filter(|value| value.is_finite() && value.length() > KNIFE_AXIS_MIN_LENGTH)
    else {
        return ball_weight(offset.length(), radius_mm * KNIFE_CROSS_RADIUS_SHARE.sqrt());
    };
    let axis_length = axis.length();
    if !axis_length.is_finite() {
        return ball_weight(offset.length(), radius_mm * KNIFE_CROSS_RADIUS_SHARE.sqrt());
    }
    let unit = axis * (1.0 / axis_length);
    let along = offset.dot(unit);
    let across = (offset - unit * along).length();
    ball_weight(along.hypot(across / KNIFE_CROSS_RADIUS_SHARE), radius_mm)
}

/// Cylinder falloff: full weight to `CYLINDER_PLATEAU * radius_mm`, then smoothstep
/// to zero at `radius_mm`; zero for a negative or non-finite distance or bad radius.
#[must_use]
pub fn cylinder_weight(distance_mm: f64, radius_mm: f64) -> f64 {
    if distance_mm >= radius_mm
        || distance_mm < 0.0
        || radius_mm <= 0.0
        || !distance_mm.is_finite()
        || !radius_mm.is_finite()
    {
        return 0.0;
    }
    let plateau = radius_mm * CYLINDER_PLATEAU;
    if distance_mm <= plateau {
        return 1.0;
    }
    let s = (1.0 - (distance_mm - plateau) / (radius_mm - plateau)).clamp(0.0, 1.0);
    s * s * (3.0 - 2.0 * s)
}

/// Weight of the selected tip at `offset`; zero at or beyond the tip radius or for a
/// bad radius; `distance_mm` must equal `offset.length()`.
#[must_use]
pub fn stamp_weight(
    tip: TipStamp,
    offset: DVec3,
    distance_mm: f64,
    axis: Option<DVec3>,
    radius_mm: f64,
) -> f64 {
    match tip {
        TipStamp::Ball => ball_weight(distance_mm, radius_mm),
        TipStamp::Knife => knife_weight(offset, axis, radius_mm),
        TipStamp::Cylinder => cylinder_weight(distance_mm, radius_mm),
    }
}

#[cfg(test)]
mod tests {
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
}
