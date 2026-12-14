//! Fixtures and topology checks shared by the crate's test modules.

use std::collections::HashSet;

use crate::{EditVertex, MeshEditBuffers, MeshEditOptions, MeshTopology};

pub(crate) fn tri_mesh(vertices: Vec<EditVertex>, indices: Vec<u32>) -> MeshEditBuffers {
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

pub(crate) fn explode_to_soup(mesh: &MeshEditBuffers) -> MeshEditBuffers {
    let vertices: Vec<EditVertex> = mesh
        .indices
        .iter()
        .map(|&index| mesh.vertices[index as usize])
        .collect();
    MeshEditBuffers {
        indices: (0..vertices.len() as u32).collect(),
        vertices,
        topology: mesh.topology,
    }
}

/// Close Holes options: healed cut line, compacted vertices.
pub(crate) fn close_holes_options() -> MeshEditOptions {
    MeshEditOptions {
        compact_vertices: true,
        heal_boundary_rims: true,
        ..MeshEditOptions::default()
    }
}

pub(crate) fn open_edge_count(indices: &[u32]) -> usize {
    let mut directed = HashSet::with_capacity(indices.len());
    for triangle in indices.as_chunks::<3>().0 {
        for edge in [
            (triangle[0], triangle[1]),
            (triangle[1], triangle[2]),
            (triangle[2], triangle[0]),
        ] {
            directed.insert(edge);
        }
    }
    directed
        .iter()
        .filter(|(a, b)| !directed.contains(&(*b, *a)))
        .count()
}
