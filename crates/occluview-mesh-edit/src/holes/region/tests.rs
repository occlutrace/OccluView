use super::{EDGE_RINGS, MARK_REACH_MEAN_EDGES, MarkedRegion};
use crate::{EditVertex, FaceSelection, MeshEditBuffers, MeshTopology};

#[test]
fn audit_mesh_edit_074_2_nan_corner_does_not_poison_region_box() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([f32::NAN, 0.0, 0.0]),
            EditVertex::at([4.0, 0.0, 0.0]),
            EditVertex::at([5.0, 0.0, 0.0]),
            EditVertex::at([4.0, 1.0, 0.0]),
            EditVertex::at([20.0, 0.0, 0.0]),
            EditVertex::at([21.0, 0.0, 0.0]),
            EditVertex::at([20.0, 1.0, 0.0]),
        ],
        indices: vec![0, 1, 2, 3, 4, 5, 6, 7, 8],
        topology: MeshTopology::TriangleMesh,
    };
    let selection = FaceSelection::new(vec![true, false, false]);
    let (region, _) = MarkedRegion::from_selection(&mesh, &selection);

    // Finite marked corners: (0,0,0) and (1,0,0). The only finite marked edge
    // is 1 long, so mean_edge = 1 and the box expands by 8 + 3 = 11:
    // x in [-11, 12], y in [-11, 11], z in [-11, 11].
    let margin = 1.0_f32 * (MARK_REACH_MEAN_EDGES + f32::from(EDGE_RINGS));
    assert!(
        (margin - 11.0).abs() < f32::EPSILON,
        "expected an 11 mean-edge box expansion"
    );
    assert_eq!(
        region.mesh.triangle_count(),
        2,
        "the near triangle at x = 4..5 is inside the finite box; the far triangle at x = 20..21 is outside"
    );
}
