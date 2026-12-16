//! Defines flatten-dab surface queries and computes displacement toward a plane.
//! Scales by strength clamped to 0..1 times weight; invalid or degenerate input yields zero.

use glam::DVec3;

/// Surface that supplies vertex positions to a flatten dab.
pub trait FlattenSurface {
    /// Position of `vertex` in mesh space.
    fn flatten_position(&self, vertex: u32) -> DVec3;
}

/// Plane a flatten dab moves the surface toward.
#[derive(Clone, Copy, Debug)]
pub struct FlattenPlane {
    /// Point on the plane in mesh-local millimeters.
    pub point: DVec3,
    /// Plane normal in mesh-local space; need not be unit length.
    pub normal: DVec3,
}

/// Displacement toward the plane, scaled by `clamp(strength, 0, 1) * weight`;
/// zero on non-positive weight or non-finite input.
pub fn flatten_displacement<S: FlattenSurface>(
    surface: &S,
    vertex: u32,
    weight: f64,
    strength: f64,
    plane: FlattenPlane,
) -> DVec3 {
    if weight <= 0.0 || !weight.is_finite() {
        return DVec3::ZERO;
    }
    if !strength.is_finite() {
        return DVec3::ZERO;
    }
    let pos = surface.flatten_position(vertex);
    if !pos.is_finite() || !plane.point.is_finite() || !plane.normal.is_finite() {
        return DVec3::ZERO;
    }
    let len = plane.normal.length();
    if !len.is_finite() || len <= 1e-12 {
        return DVec3::ZERO;
    }
    let unit = plane.normal * (1.0 / len);
    let share = strength.clamp(0.0, 1.0) * weight;
    let out = unit * ((plane.point - pos).dot(unit) * share);
    if out.is_finite() { out } else { DVec3::ZERO }
}
