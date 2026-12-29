//! Tests for polygon triangulation.

use glam::Vec3;

use super::triangulate;

#[test]
fn tiny_concave_notch_keeps_winding() {
    let t = 2.0_f32.powi(-24);
    let points = vec![
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(t, 0.0, 0.0),
        Vec3::new(t, t, 0.0),
        Vec3::new(2.0 * t, 0.0, 0.0),
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(1.0, 1.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
    ];

    let mut out = Vec::new();
    triangulate(&points, &mut out, "test", 0).expect("the polygon triangulates");
    assert_eq!(out.len(), points.len() - 2, "an n-gon needs n-2 triangles");
    for &[a, b, c] in &out {
        let pa = points[a].as_dvec3();
        let pb = points[b].as_dvec3();
        let pc = points[c].as_dvec3();
        let signed_area = (pb - pa).cross(pc - pa).z;
        assert!(
            signed_area >= 0.0,
            "triangle [{a}, {b}, {c}] is wound against the polygon outline: signed area {signed_area}"
        );
    }
}
