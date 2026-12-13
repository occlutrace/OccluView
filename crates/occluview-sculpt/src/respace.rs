//! Tangential vertex-spacing relaxation for the live remesh loop.
//!
//! Proposes targets only; the session owns step limits, masks, surface checks
//! and undo.

use glam::DVec3;

/// Per-pass share of the tangential step a full-weight vertex takes.
pub const RESPACE_GAIN: f64 = 0.5;

/// Surface queries for a weighted selection. Vertex ids are the caller's space.
pub trait RespaceSurface {
    fn respace_position(&self, vertex: u32) -> DVec3;
    fn respace_normal(&self, vertex: u32) -> DVec3;
    fn respace_neighbors(&self, vertex: u32) -> &[u32];
}

/// Where `vertex` should land: its one-ring centroid with the normal removed,
/// moved by `clamp(gain * weight, 0, 1)`. `None` on a short ring, a degenerate
/// normal or a step below roundoff.
pub fn tangential_respace_target<S: RespaceSurface + ?Sized>(
    surface: &S,
    vertex: u32,
    gain: f64,
    weight: f64,
) -> Option<DVec3> {
    if weight <= 0.0 || !weight.is_finite() || gain <= 0.0 {
        return None;
    }
    let ring = surface.respace_neighbors(vertex);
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
        return None;
    };
    let step = tangent * (gain * weight).clamp(0.0, 1.0);
    if !step.is_finite() || step.length() <= 1e-15 {
        return None;
    }
    Some(here + step)
}
