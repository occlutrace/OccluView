//! Tangential vertex-spacing relaxation used by the live remesh loop.
//!
//! Moves a vertex toward its one-ring centroid with the normal component
//! removed, so spacing evens out and the local surface is preserved. It
//! proposes targets; the session owns step limits, protection masks, surface
//! checks and undo records.

use glam::DVec3;

/// Per-pass share of the tangential centroid offset a full-weight vertex takes.
pub const RESPACE_GAIN: f64 = 0.5;

/// What the pass needs to know about the surface under a weighted selection.
/// Vertex ids are the caller's own index space; normals are unit.
pub trait RespaceSurface {
    /// Position of a vertex in the caller's own index space.
    fn respace_position(&self, vertex: u32) -> DVec3;
    /// Unit surface normal at a vertex.
    fn respace_normal(&self, vertex: u32) -> DVec3;
    /// One-ring neighbours of a vertex.
    fn respace_neighbors(&self, vertex: u32) -> &[u32];
}

/// Where `vertex` should land: its one-ring centroid with the normal component
/// removed, moved by `clamp(gain * weight, 0, 1)`. `None` when the ring has
/// fewer than two neighbours, the normal is degenerate, or the step is below
/// roundoff.
///
/// The step is tangential, so it redistributes spacing without moving the
/// local surface.
pub fn tangential_respace_target<S: RespaceSurface + ?Sized>(
    surface: &S,
    vertex: u32,
    gain: f64,
    weight: f64,
) -> Option<DVec3> {
    // Non-positive or non-finite weight or gain: no move.
    if weight <= 0.0 || !weight.is_finite() || gain <= 0.0 {
        return None;
    }
    let ring = surface.respace_neighbors(vertex);
    // Fewer than two neighbours has no centroid to even toward.
    if ring.len() < 2 {
        return None;
    }
    let mut mean = DVec3::ZERO;
    for &neighbor in ring {
        mean += surface.respace_position(neighbor);
    }
    mean *= 1.0 / ring.len() as f64;
    let here = surface.respace_position(vertex);
    let normal = surface.respace_normal(vertex).normalize_or_zero();
    let delta = mean - here;
    let tangent = if normal.length() > 1e-12 {
        delta - (normal * delta.dot(normal))
    } else {
        // No usable normal: no tangential direction.
        return None;
    };
    let step = tangent * (gain * weight).clamp(0.0, 1.0);
    if !step.is_finite() || step.length() <= 1e-15 {
        return None;
    }
    Some(here + step)
}
