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
mod tests;
