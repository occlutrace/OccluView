//! Surface queries and displacement clamping for knot sculpt dabs.
//! Tangential travel is capped at half the shortest ring edge and weight is clamped to one.

use glam::DVec3;

/// Tangential travel as a share of the shortest ring edge.
pub const KNOT_TANGENT_SHARE: f64 = 0.5;

/// Surface queries that bound one dab against the local ring.
pub trait KnotSurface {
    /// Return the surface position of `vertex`.
    fn knot_position(&self, vertex: u32) -> DVec3;
    /// Return the surface normal at `vertex`; need not be unit length.
    fn knot_normal(&self, vertex: u32) -> DVec3;
    /// Return the vertices joined to `vertex` by one edge.
    fn knot_neighbors(&self, vertex: u32) -> &[u32];
}

/// Project a dab onto the surface frame and clamp tangential travel.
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
    let w = weight.min(1.0);
    let here = surface.knot_position(vertex);
    let normal = surface.knot_normal(vertex);
    let normal_length = normal.length();
    if !normal.is_finite() || !normal_length.is_finite() || normal_length <= 1e-12 {
        return raw * w;
    }
    let unit = normal * (1.0 / normal_length);
    let along = raw.dot(unit);
    let tangent = raw - unit * along;
    let travel = tangent.length();
    if travel <= 0.0 || !travel.is_finite() {
        return raw * w;
    }
    // Shortest finite ring edge; a NaN edge must not set the bound.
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

#[cfg(test)]
mod tests {
    use super::*;

    struct OverflowNormal;

    impl KnotSurface for OverflowNormal {
        fn knot_position(&self, vertex: u32) -> DVec3 {
            if vertex == 0 { DVec3::ZERO } else { DVec3::X }
        }

        fn knot_normal(&self, _vertex: u32) -> DVec3 {
            DVec3::splat(f64::MAX)
        }

        fn knot_neighbors(&self, _vertex: u32) -> &[u32] {
            &[1]
        }
    }

    #[test]
    fn overflowing_normal_falls_back_to_scaled_raw_displacement() {
        let raw = DVec3::new(0.0, 2.0, 0.0);
        assert_eq!(
            clamp_dab_displacement(&OverflowNormal, 0, 0.5, raw),
            raw * 0.5
        );
    }
}
