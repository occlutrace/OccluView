use super::fill_holes;
use crate::{EditVertex, MeshEditBuffers, MeshEditError, MeshEditOptions, MeshTopology};

#[test]
fn fill_holes_rejects_a_non_finite_vertex_position() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
            EditVertex::at([0.0, 0.0, f32::NAN]),
        ],
        indices: vec![3, 1, 0, 3, 2, 1, 3, 0, 2, 0, 1, 2],
        topology: MeshTopology::TriangleMesh,
    };
    assert!(matches!(
        fill_holes(&mesh, None, MeshEditOptions::default()),
        Err(MeshEditError::MalformedMesh { .. })
    ));
}
