//! Flatten (Minus) dab displacement, shared by every sculpt session.
//!
//! Moves each selected vertex toward the selection plane along its normal by its
//! weighted share of the signed distance, so a bump levels without sliding
//! sideways. Selection, protection and undo belong to the calling session.

use glam::DVec3;

/// What flattening needs from the caller's surface.
pub trait FlattenSurface {
    /// Position of a vertex in the caller's index space.
    fn flatten_position(&self, vertex: u32) -> DVec3;
}

/// Displacement of one vertex toward the plane, scaled by
/// `clamp(strength, 0, 1)` and `weight`; zero for a non-positive weight, a
/// non-finite input, or a normal shorter than 1e-12 mm.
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
    // Huge coordinates must not reach the mesh as infinity.
    if out.is_finite() {
        out
    } else {
        DVec3::ZERO
    }
}
