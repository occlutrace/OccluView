//! Sculpt tip kinds and their falloff weights.
//!
//! Weights are dimensionless in `[0, 1]`. A ball or cylinder weight is zero at
//! and beyond its radius; a knife weight is zero at and beyond the tip radius in
//! its elliptical metric. Distances and radii use the caller's length unit
//! (millimeters in the application). A knife tip without a usable axis falls
//! back to an equal-area ball. The same falloffs are evaluated in
//! `occluview-render`'s `shaders/sculpt_field.wgsl` with the same constants;
//! change both together.

use glam::DVec3;

/// Falloff profile of a sculpt tip; the `u32` discriminants are the serialized values.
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
    /// Decode a serialized tip value; `None` when it is not a known tip.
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

/// Axis length, in the caller's length unit, at or below which the knife falls
/// back to a ball.
pub const KNIFE_AXIS_MIN_LENGTH: f64 = 1e-12;

/// Spherical falloff `t^2`; zero at or beyond the radius, for a non-positive or
/// non-finite radius, or for a non-finite distance. `distance_mm` is a length; a
/// negative finite value with a positive radius is treated as zero.
#[must_use]
pub fn ball_weight(distance_mm: f64, radius_mm: f64) -> f64 {
    if distance_mm >= radius_mm
        || radius_mm <= 0.0
        || !distance_mm.is_finite()
        || !radius_mm.is_finite()
    {
        return 0.0;
    }
    let t = (1.0 - distance_mm / radius_mm).clamp(0.0, 1.0);
    t * t
}

/// Oriented knife edge; without a usable axis it falls back to an equal-area ball.
/// A non-finite offset or a non-positive radius yields zero.
#[must_use]
pub fn knife_weight(offset: DVec3, axis: Option<DVec3>, radius_mm: f64) -> f64 {
    if !offset.is_finite() {
        return 0.0;
    }
    let cross_share = KNIFE_CROSS_RADIUS_SHARE;
    let minimum_axis_length = KNIFE_AXIS_MIN_LENGTH;
    let Some(axis) = axis.filter(|value| value.is_finite() && value.length() > minimum_axis_length)
    else {
        return ball_weight(offset.length(), radius_mm * cross_share.sqrt());
    };
    let axis_length = axis.length();
    if !axis_length.is_finite() {
        return ball_weight(offset.length(), radius_mm * cross_share.sqrt());
    }
    let unit = axis * (1.0 / axis_length);
    let along = offset.dot(unit);
    let across = (offset - unit * along).length();
    ball_weight(along.hypot(across / cross_share), radius_mm)
}

/// Cylinder falloff: full weight to the plateau, then smoothstep to zero at the
/// radius; zero for a non-positive or non-finite radius or distance. A negative
/// finite distance with a positive radius is treated as zero.
#[must_use]
pub fn cylinder_weight(distance_mm: f64, radius_mm: f64) -> f64 {
    if distance_mm >= radius_mm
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

/// Weight of the selected tip at `offset` and `distance_mm`, zero at or beyond the
/// tip radius. `distance_mm` is a non-negative length; the knife tip reads `offset`
/// and `axis` and ignores `distance_mm`.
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
        assert!(close(ball_weight(0.0, f64::INFINITY), 0.0));
        assert!(close(cylinder_weight(0.0, 2.0), 1.0));
        assert!(close(cylinder_weight(2.0 * CYLINDER_PLATEAU, 2.0), 1.0));
        assert!(close(cylinder_weight(2.0, 2.0), 0.0));
        assert_eq!(TipStamp::from_u32(3), None);
    }
}
