//! Sculpt tip kinds and their radial weight fields.

use glam::DVec3;

/// Radial weight profile of a sculpt tip.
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
/// Radius share measured across the knife edge.
pub const KNIFE_CROSS_RADIUS_SHARE: f64 = 0.55;
/// Axis length at or below which the knife falls back to a ball.
pub const KNIFE_AXIS_MIN_LENGTH: f64 = 1e-12;

/// Spherical falloff `t^2`; zero outside the radius or for non-finite input.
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

/// Cylinder falloff: full weight to the plateau, then smoothstep to zero at the radius.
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

/// Weight of the selected tip at `offset` and `distance_mm`, zero outside the radius.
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
}
