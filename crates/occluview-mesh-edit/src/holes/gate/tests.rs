use glam::{Mat3, Vec3};

use super::{border_perimeter_threshold, rim_exceeds_size_cap};
use crate::{EditVertex, MeshEditBuffers, MeshEditOptions, MeshTopology};

#[test]
fn selection_raises_the_edge_cap_to_the_close_holes_ceiling() {
    let options = MeshEditOptions {
        max_boundary_loop: 10,
        ..MeshEditOptions::default()
    };
    let boundary_loop = vec![0_usize; 100];
    assert!(
        !rim_exceeds_size_cap(&boundary_loop, 0.0, true, options),
        "a selection raises the edge cap to the ceiling"
    );
    assert!(
        rim_exceeds_size_cap(&boundary_loop, 0.0, false, options),
        "without a selection the option limit applies"
    );
}

#[test]
fn rim_perimeter_cap_is_exceeded_only_above_the_limit() {
    let options = MeshEditOptions {
        max_rim_perimeter_mm: Some(2.0),
        ..MeshEditOptions::default()
    };
    let boundary_loop = [0_usize, 1, 2];
    assert!(!rim_exceeds_size_cap(&boundary_loop, 2.0, false, options));
    assert!(rim_exceeds_size_cap(&boundary_loop, 2.5, false, options));
}

#[test]
fn the_scan_border_threshold_does_not_change_when_the_scan_is_rotated() {
    let square = MeshEditBuffers {
        vertices: [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]
            .map(|[x, y]| EditVertex::at([x, y, 0.0]))
            .to_vec(),
        indices: vec![0, 1, 2, 0, 2, 3],
        topology: MeshTopology::TriangleMesh,
    };
    let posed = Mat3::from_axis_angle(Vec3::Z, std::f32::consts::FRAC_PI_4);
    let at_rest = border_perimeter_threshold(&square, &[], Mat3::IDENTITY);
    let turned = border_perimeter_threshold(&square, &[], posed);
    assert!((at_rest - 200.0_f64.sqrt()).abs() < 1e-4, "{at_rest}");
    assert!((turned - at_rest).abs() < 1e-4, "{at_rest} became {turned}");

    let scaled = border_perimeter_threshold(&square, &[], posed * 2.0);
    assert!((scaled - 2.0 * at_rest).abs() < 1e-4, "{scaled}");
}
