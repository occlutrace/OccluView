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
