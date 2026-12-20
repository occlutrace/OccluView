use super::*;

#[test]
fn prepare_accepts_a_whole_triangle_mesh() {
    let buffers = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
        ],
        indices: vec![0, 1, 2],
        topology: MeshTopology::TriangleMesh,
    };
    assert!(BrushSession::prepare(&buffers, 1.0).is_ok());
}

#[test]
fn prepare_rejects_a_point_cloud() {
    let buffers = MeshEditBuffers {
        vertices: vec![EditVertex::at([0.0, 0.0, 0.0])],
        indices: Vec::new(),
        topology: MeshTopology::PointCloud,
    };
    assert!(matches!(
        BrushSession::prepare(&buffers, 1.0),
        Err(MeshEditError::MalformedMesh { .. })
    ));
}

#[test]
fn prepare_rejects_a_triangle_mesh_without_triangles() {
    let buffers = MeshEditBuffers {
        vertices: vec![EditVertex::at([0.0, 0.0, 0.0])],
        indices: Vec::new(),
        topology: MeshTopology::TriangleMesh,
    };
    assert!(matches!(
        BrushSession::prepare(&buffers, 1.0),
        Err(MeshEditError::MalformedMesh { .. })
    ));
}

#[test]
fn prepare_rejects_an_index_count_that_is_not_whole_triangles() {
    let buffers = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
        ],
        indices: vec![0, 1],
        topology: MeshTopology::TriangleMesh,
    };
    assert!(matches!(
        BrushSession::prepare(&buffers, 1.0),
        Err(MeshEditError::MalformedMesh { .. })
    ));
}

#[test]
fn prepare_rejects_an_index_past_the_last_vertex() {
    let buffers = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
        ],
        indices: vec![0, 1, 3],
        topology: MeshTopology::TriangleMesh,
    };
    assert!(matches!(
        BrushSession::prepare(&buffers, 1.0),
        Err(MeshEditError::MalformedMesh { .. })
    ));
}

#[test]
fn prepare_rejects_a_non_finite_vertex_position() {
    let buffers = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([f32::NAN, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
        ],
        indices: vec![0, 1, 2],
        topology: MeshTopology::TriangleMesh,
    };
    assert!(matches!(
        BrushSession::prepare(&buffers, 1.0),
        Err(MeshEditError::MalformedMesh { .. })
    ));
}
