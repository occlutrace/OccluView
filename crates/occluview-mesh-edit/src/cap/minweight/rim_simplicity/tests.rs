use super::*;
use crate::cap::minweight::MAX_RIM_EDGES_HIERARCHICAL;

#[test]
fn simplicity_budget_covers_the_hierarchical_rim_ceiling() {
    let n = MAX_RIM_EDGES_HIERARCHICAL as u64;
    assert!((n - 1) * (n - 2) / 2 - 1 <= RIM_SIMPLICITY_PAIR_BUDGET);
}

#[test]
fn rim_simplicity_is_scale_independent() {
    let crossed = [
        Vec3::new(-1.0, -1.0, 0.0),
        Vec3::new(1.0, 1.0, 0.0),
        Vec3::new(-1.0, 1.0, 0.0),
        Vec3::new(1.0, -1.0, 0.0),
    ];
    let square = [crossed[0], crossed[3], crossed[1], crossed[2]];
    for scale in [1.0e-20_f32, 1.0e-10, 1.0e-4, 1.0, 1.0e20] {
        assert!(rim_is_simple_3d(&square.map(|point| point * scale)));
        assert!(
            !rim_is_simple_3d(&crossed.map(|point| point * scale)),
            "a crossing remains damage at scale {scale}"
        );
    }
}

#[test]
fn rim_simplicity_passes_simple_wiggles_and_catches_crossings() {
    let n = 60;
    let wiggly: Vec<Vec3> = (0..n)
        .map(|k| {
            let t = (k as f32 + 0.45 * (k as f32).sin()) / n as f32;
            let a = t * std::f32::consts::TAU;
            let r = 10.0 + 1.5 * (a * 4.0).sin();
            Vec3::new(r * a.cos(), r * a.sin(), 1.2 * (a * 3.0).cos())
        })
        .collect();
    assert!(
        rim_is_simple_3d(&wiggly),
        "a wiggly rim with non-uniform edges must stay simple"
    );

    let crossing = vec![
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 1.0, 0.0),
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
    ];
    assert!(
        !rim_is_simple_3d(&crossing),
        "a real self-crossing must still be refused"
    );
}

#[test]
fn audit_mesh_edit_072_2_zero_length_edge_on_another_edge_is_not_simple() {
    let points = [
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(-1.0, 0.0, 0.0),
    ];
    assert!(
        !rim_is_simple_3d(&points),
        "a zero-length edge touching the interior of another edge is self-contact"
    );
}
