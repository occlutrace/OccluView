use super::*;
use crate::{EditVertex, MeshTopology};

#[test]
fn a_trailing_partial_triangle_is_ignored_by_incidence() {
    let mesh = MeshEditBuffers {
        vertices: [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [5.0, 5.0, 5.0],
        ]
        .map(EditVertex::at)
        .to_vec(),
        indices: vec![0, 1, 2, 3],
        topology: MeshTopology::TriangleMesh,
    };
    let incidence = VertexTriangleIncidence::build(&mesh);
    assert_eq!(incidence.triangles_of(0), &[0_usize][..]);
    assert!(incidence.triangles_of(3).is_empty());
}

#[test]
fn triangles_of_an_out_of_range_vertex_returns_empty() {
    let mesh = MeshEditBuffers {
        vertices: Vec::new(),
        indices: Vec::new(),
        topology: MeshTopology::TriangleMesh,
    };
    let incidence = VertexTriangleIncidence::build(&mesh);
    assert!(incidence.triangles_of(usize::MAX).is_empty());
}

#[test]
fn high_valence_vertex_adjacency_build_is_linear() {
    let rim_len = 50_000usize;
    let mut vertices = Vec::with_capacity(rim_len + 1);
    vertices.push(EditVertex::at([0.0, 0.0, 0.0]));
    for index in 0..rim_len {
        let angle = std::f32::consts::TAU * (index as f32) / (rim_len as f32);
        vertices.push(EditVertex::at([angle.cos(), angle.sin(), 0.0]));
    }
    let mut indices = Vec::with_capacity(rim_len * 3);
    for index in 0..rim_len {
        let a = 1 + index as u32;
        let b = 1 + ((index + 1) % rim_len) as u32;
        indices.extend_from_slice(&[0, a, b]);
    }
    let mesh = MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    };
    let started = std::time::Instant::now();
    let adjacency = build_vertex_adjacency(&mesh);
    assert_eq!(
        adjacency[0].len(),
        rim_len,
        "the hub keeps every distinct neighbor"
    );
    assert!(
        started.elapsed() < std::time::Duration::from_secs(2),
        "high-valence adjacency must build in time linear in the edge count"
    );
}
