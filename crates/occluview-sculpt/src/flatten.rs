//! Flatten (Minus) dab displacement; selection, protection and undo belong to the caller.

use glam::DVec3;

/// Surface that supplies vertex positions to a flatten dab.
pub trait FlattenSurface {
    /// Position of `vertex` in mesh space.
    fn flatten_position(&self, vertex: u32) -> DVec3;
}

/// Displacement toward the plane, scaled by `clamp(strength, 0, 1)` and `weight`; zero on non-finite input or a non-positive weight.
#[allow(clippy::too_many_arguments)]
pub fn flatten_displacement<S: FlattenSurface>(
    surface: &S,
    vertex: u32,
    weight: f64,
    strength: f64,
    plane_point: DVec3,
    plane_normal: DVec3,
) -> DVec3 {
    if weight <= 0.0 || !weight.is_finite() {
        return DVec3::ZERO;
    }
    if !strength.is_finite() {
        return DVec3::ZERO;
    }
    let pos = surface.flatten_position(vertex);
    if !pos.is_finite() || !plane_point.is_finite() || !plane_normal.is_finite() {
        return DVec3::ZERO;
    }
    let len = plane_normal.length();
    if !len.is_finite() || len <= 1e-12 {
        return DVec3::ZERO;
    }
    let unit = plane_normal * (1.0 / len);
    let share = strength.clamp(0.0, 1.0) * weight;
    let out = unit * ((plane_point - pos).dot(unit) * share);
    if out.is_finite() {
        out
    } else {
        DVec3::ZERO
    }
}
