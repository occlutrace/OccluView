//! Tangential vertex-spacing relaxation for the live remesh loop; proposes targets only.

use glam::DVec3;

/// Share of the tangential step a full-weight vertex takes per pass.
pub const RESPACE_GAIN: f64 = 0.5;

/// Surface queries for a weighted selection; ids are the caller's space.
pub trait RespaceSurface {
    /// Position of `vertex` in the same frame as its neighbors.
    fn respace_position(&self, vertex: u32) -> DVec3;
    /// Normal at `vertex`; normalized before projection.
    fn respace_normal(&self, vertex: u32) -> DVec3;
    /// One-ring neighbor ids of `vertex`; fewer than two yields no target.
    fn respace_neighbors(&self, vertex: u32) -> &[u32];
}

/// One-ring centroid offset with the normal removed, scaled by
/// `clamp(gain * weight, 0, 1)`; `None` on a short ring, degenerate normal, or
/// negligible step.
pub fn tangential_respace_target<S: RespaceSurface + ?Sized>(
    surface: &S,
    vertex: u32,
    gain: f64,
    weight: f64,
) -> Option<DVec3> {
    if !gain.is_finite() || !weight.is_finite() || gain <= 0.0 || weight <= 0.0 {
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
    let target = here + step;
    target.is_finite().then_some(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Ring {
        positions: [DVec3; 3],
        neighbors: [u32; 2],
    }

    impl RespaceSurface for Ring {
        fn respace_position(&self, vertex: u32) -> DVec3 {
            self.positions[vertex as usize]
        }

        fn respace_normal(&self, _vertex: u32) -> DVec3 {
            DVec3::Z
        }

        fn respace_neighbors(&self, vertex: u32) -> &[u32] {
            assert_eq!(vertex, 0);
            &self.neighbors
        }
    }

    #[test]
    fn non_finite_gain_is_rejected() {
        let ring = Ring {
            positions: [
                DVec3::ZERO,
                DVec3::new(1.0, 0.0, 0.0),
                DVec3::new(0.0, 1.0, 0.0),
            ],
            neighbors: [1, 2],
        };
        assert_eq!(
            tangential_respace_target(&ring, 0, f64::INFINITY, 1.0),
            None
        );
        assert!(tangential_respace_target(&ring, 0, RESPACE_GAIN, 1.0).is_some());
    }
}
