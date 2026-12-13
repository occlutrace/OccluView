//! Dab-displacement clamping that cannot tear topology, shared by sculpt sessions.
//!
//! A dab proposal near the selection rim can drag free vertices away from held
//! ones and open a rip. The clamp lives here, where the proposal is projected
//! onto the surface before it is written.
//!
//! INVARIANT: with a usable normal and ring edges, the output never moves a
//! vertex tangentially further than half its shortest ring edge, and a held
//! vertex (weight 0) stays exactly 0. Half an edge cannot cross the neighbour
//! it is measured against, so vertex ordering around the ring survives any
//! single dab. Normal motion is passed through at the selection weight:
//! leaving the surface is shape, which the session owns, while sliding along
//! it is topology, which this clamp owns.
//!
//! The function proposes, never writes: step budgets, protection masks and
//! undo records stay in the owning session.

use glam::DVec3;

/// Tangential travel as a share of the shortest ring edge. Half an edge keeps
/// the ring ordered; the full edge would let a vertex cross its neighbour.
pub const KNOT_TANGENT_SHARE: f64 = 0.5;

/// What the clamp needs from the caller: position, unit normal and one-ring
/// neighbours per vertex id.
pub trait KnotSurface {
    /// Position of a vertex in the caller's own index space.
    fn knot_position(&self, vertex: u32) -> DVec3;
    /// Unit surface normal at a vertex.
    fn knot_normal(&self, vertex: u32) -> DVec3;
    /// One-ring neighbours of a vertex.
    fn knot_neighbors(&self, vertex: u32) -> &[u32];
}

/// Project one vertex's raw dab displacement onto its local surface frame and
/// clamp the tangential part to `KNOT_TANGENT_SHARE` of the shortest ring edge.
/// The normal part passes through at the weight. Held stays exactly zero, a
/// NaN proposal is refused, and callers feeding an already-weighted
/// displacement pass weight 1.0.
pub fn clamp_dab_displacement<S: KnotSurface + ?Sized>(
    surface: &S,
    vertex: u32,
    weight: f64,
    raw: DVec3,
) -> DVec3 {
    // Zero or non-finite weight leaves the vertex held exactly.
    if weight <= 0.0 || !weight.is_finite() {
        return DVec3::ZERO;
    }
    // Non-finite proposal produces no motion.
    if !raw.is_finite() {
        return DVec3::ZERO;
    }
    // A session bug handing in a weight above one must not amplify the stroke.
    let w = weight.min(1.0);
    let here = surface.knot_position(vertex);
    let normal = surface.knot_normal(vertex);
    // A degenerate normal leaves only the weight-scaled proposal.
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
    // Shortest FINITE ring edge. Non-finite neighbour positions are skipped,
    // never trusted: a NaN edge would mint a NaN bound and launder the NaN
    // this function exists to stop.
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
    // An isolated vertex has no neighbours to tear away from; with no finite
    // edge at all the mesh is corrupt beyond a topological verdict, and the
    // finite weight-scaled proposal is still the only finite answer.
    if edges == 0 || !shortest.is_finite() {
        return raw * w;
    }
    // Coincident neighbours separate under any tangential move, so a zero
    // shortest edge removes the tangential share while the normal pass keeps
    // the dab alive.
    let bound = KNOT_TANGENT_SHARE * shortest.max(0.0);
    if travel <= bound {
        return raw * w;
    }
    if bound <= 0.0 {
        return unit * (along * w);
    }
    // Shrink the tangential share to the bound; the normal share is unchanged.
    (unit * (along * w)) + (tangent * ((bound / travel) * w))
}
