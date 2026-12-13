//! Dab-displacement clamping that cannot tear topology.
//! The clamp projects the proposal onto the surface and caps tangential travel at
//! half the shortest ring edge; normal travel passes through at the selection weight.
//! It only proposes: step budgets, masks and undo stay in the session.

use glam::DVec3;

/// Tangential travel as a share of the shortest ring edge.
pub const KNOT_TANGENT_SHARE: f64 = 0.5;

/// What the clamp needs: position, unit normal and one-ring neighbours per vertex.
pub trait KnotSurface {
    /// Position in the caller's index space.
    fn knot_position(&self, vertex: u32) -> DVec3;
    /// Unit surface normal.
    fn knot_normal(&self, vertex: u32) -> DVec3;
    /// One-ring neighbours.
    fn knot_neighbors(&self, vertex: u32) -> &[u32];
}

/// Project a raw dab onto the surface frame and clamp tangential travel.
/// Held vertices stay zero; non-finite input is refused and weight is capped at 1.
pub fn clamp_dab_displacement<S: KnotSurface + ?Sized>(
    surface: &S,
    vertex: u32,
    weight: f64,
    raw: DVec3,
) -> DVec3 {
    if weight <= 0.0 || !weight.is_finite() {
        return DVec3::ZERO;
    }
    if !raw.is_finite() {
        return DVec3::ZERO;
    }
    // Cap weight so a caller bug cannot amplify the stroke.
    let w = weight.min(1.0);
    let here = surface.knot_position(vertex);
    let normal = surface.knot_normal(vertex);
    if !normal.is_finite() || normal.length() <= 1e-12 {
        return raw * w;
    }
    let unit = normal * (1.0 / normal.length());
    let along = raw.dot(unit);
    let tangent = raw - unit * along;
    let travel = tangent.length();
    if travel <= 0.0 || !travel.is_finite() {
        return raw * w;
    }
    // Shortest finite ring edge. Non-finite neighbours are skipped so a NaN edge
    // cannot set the bound.
    let mut shortest = f64::INFINITY;
    let mut edges = 0usize;
    for &neighbor in surface.knot_neighbors(vertex) {
        let edge = (surface.knot_position(neighbor) - here).length();
        if edge.is_finite() {
            edges += 1;
            if edge < shortest {
                shortest = edge;
            }
        }
    }
    // No finite edge; the weight-scaled proposal is the only finite answer.
    if edges == 0 || !shortest.is_finite() {
        return raw * w;
    }
    let bound = KNOT_TANGENT_SHARE * shortest.max(0.0);
    if travel <= bound {
        return raw * w;
    }
    if bound <= 0.0 {
        return unit * (along * w);
    }
    (unit * (along * w)) + (tangent * ((bound / travel) * w))
}
