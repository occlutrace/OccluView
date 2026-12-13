//! Flatten (Minus) dab displacement, shared by every sculpt session.
//!
//! A flatten dab moves each selected vertex toward the selection plane along
//! the plane normal by its weighted share of the signed distance, so a bump
//! levels without sliding sideways. The plane is built by the calling session,
//! which owns selection, protection and undo; this module answers one vertex
//! at a time.

use glam::DVec3;

/// What flattening needs from the caller's surface: one position per vertex id.
pub trait FlattenSurface {
    /// Position of a vertex in the caller's own index space.
    fn flatten_position(&self, vertex: u32) -> DVec3;
}

/// The signed distance from the plane along the unit normal, scaled by
/// `clamp(strength, 0, 1)` and `weight`. Returns zero for a non-positive or
/// non-finite weight, a non-finite strength, position or plane, or a normal
/// shorter than 1e-12 mm. Callers that already applied weight pass 1.0.
#[allow(clippy::too_many_arguments)]
pub fn flatten_displacement<S: FlattenSurface>(
    surface: &S,
    vertex: u32,
    weight: f64,
    strength: f64,
    plane_point: DVec3,
    plane_normal: DVec3,
) -> DVec3 {
    // Zero or non-finite weight leaves the vertex held exactly.
    if weight <= 0.0 || !weight.is_finite() {
        return DVec3::ZERO;
    }
    // Non-finite strength produces no motion.
    if !strength.is_finite() {
        return DVec3::ZERO;
    }
    let pos = surface.flatten_position(vertex);
    // Non-finite position or plane produces no motion.
    if !pos.is_finite() || !plane_point.is_finite() || !plane_normal.is_finite() {
        return DVec3::ZERO;
    }
    // A degenerate normal defines no plane.
    let len = plane_normal.length();
    if !len.is_finite() || len <= 1e-12 {
        return DVec3::ZERO;
    }
    let unit = plane_normal * (1.0 / len);
    // Strength is the share of the way to the plane; clamp it to [0, 1].
    let share = strength.clamp(0.0, 1.0) * weight;
    let out = unit * ((plane_point - pos).dot(unit) * share);
    // Overflow from huge coordinates must not reach the mesh as infinity.
    if out.is_finite() {
        out
    } else {
        DVec3::ZERO
    }
}
