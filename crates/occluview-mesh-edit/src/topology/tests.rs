use super::*;
use crate::model::types::MeshTopology;

#[test]
fn indices_without_vertices_are_rejected() {
    let mesh = MeshEditBuffers {
        vertices: Vec::new(),
        indices: vec![0, 1, 2],
        topology: MeshTopology::TriangleMesh,
    };
    assert!(matches!(
        canonical_topology(&mesh, TopologyWeldPolicy::PositionOnly),
        Err(MeshEditError::MalformedMesh { .. })
    ));
}

#[test]
fn weld_key_folds_negative_zero_and_respects_payload_policy() {
    let mut mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([-0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
        ],
        indices: vec![0, 2, 3, 1, 2, 3],
        topology: MeshTopology::TriangleMesh,
    };

    let folded = canonical_topology(&mesh, TopologyWeldPolicy::FullPayload).expect("weld key");
    assert_eq!(folded.indices, vec![0, 2, 3, 0, 2, 3]);
    assert_eq!(folded.merged_vertex_count, 1);

    mesh.vertices[1].color = [10, 20, 30, 255];
    let colored = canonical_topology(&mesh, TopologyWeldPolicy::FullPayload).expect("weld key");
    assert_eq!(colored.merged_vertex_count, 0);

    let positioned = canonical_topology(&mesh, TopologyWeldPolicy::PositionOnly).expect("weld key");
    assert_eq!(positioned.indices, vec![0, 2, 3, 0, 2, 3]);
    assert_eq!(positioned.merged_vertex_count, 1);
}

#[test]
fn full_payload_weld_key_ignores_normals_and_uvs() {
    let mut mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
        ],
        indices: vec![0, 2, 1],
        topology: MeshTopology::TriangleMesh,
    };
    mesh.vertices[1].normal = [0.0, 0.0, 1.0];
    mesh.vertices[1].uv = [0.5, 0.5];

    let canonical = canonical_topology(&mesh, TopologyWeldPolicy::FullPayload).expect("weld key");
    assert_eq!(canonical.indices, vec![0, 2, 0]);
    assert_eq!(canonical.merged_vertex_count, 1);
}
