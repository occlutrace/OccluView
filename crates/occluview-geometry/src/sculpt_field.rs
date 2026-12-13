//! Sculpt tip kinds and their radial weight fields.

use glam::DVec3;

/// The tip family used by live sculpt strokes and their surface feedback.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TipStamp {
    /// Spherical falloff.
    Ball = 0,
    /// Narrow, travel-aligned edge with a blended transverse shoulder.
    Knife = 1,
    /// Flat-ended stamp with a blended rim.
    Cylinder = 2,
}

impl TipStamp {
    /// Decode a wire tag, or return `None` for an unknown value.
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

/// Cylinder plateau as a share of the brush radius, 0..1.
pub const CYLINDER_PLATEAU: f64 = 0.8;
/// Transverse knife reach as a share of its along-stroke radius.
pub const KNIFE_CROSS_RADIUS_SHARE: f64 = 0.55;
/// Minimum stroke-axis length, in the offset's units, that still defines a
/// knife bearing.
pub const KNIFE_AXIS_MIN_LENGTH: f64 = 1e-12;

/// Spherical stamp falloff `t^2` for `t = clamp(1 - distance_mm / radius_mm)`;
/// zero outside the radius or for non-finite input.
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

/// Oriented knife edge with along-stroke reach `radius_mm` and transverse
/// reach `radius_mm * KNIFE_CROSS_RADIUS_SHARE`. Without a usable axis it
/// falls back to a ball with the equal-area radius.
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

/// Flat stamp: full weight inside `CYLINDER_PLATEAU * radius_mm`, smoothstep
/// to zero at `radius_mm`.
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

/// Stamp weight in `0..=1` for a tip. Ball and Cylinder use `distance_mm` and
/// ignore `offset`/`axis`; Knife uses `offset` and the optional stroke
/// `axis`, which is in the same space as `offset`.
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
