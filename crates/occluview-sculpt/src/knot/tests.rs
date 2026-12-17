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
