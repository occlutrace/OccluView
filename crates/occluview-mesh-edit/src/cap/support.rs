//! Shared support structures for cap construction and refinement.

use std::collections::{HashMap, HashSet};

use glam::Vec3;

use super::fair::RimSupport;
use crate::MeshEditBuffers;

pub(crate) type TakenTriangles = HashSet<[usize; 3]>;

#[expect(
    clippy::manual_midpoint,
    reason = "preserve established last-bit cap geometry while avoiding overflow"
)]
pub(crate) fn average_f32(a: f32, b: f32) -> f32 {
    let midpoint = (a + b) * 0.5;
    if midpoint.is_finite() || !a.is_finite() || !b.is_finite() {
        midpoint
    } else {
        a * 0.5 + b * 0.5
    }
}

pub(crate) struct VertexTriangleIncidence {
    offsets: Vec<usize>,
    data: Vec<usize>,
}

impl VertexTriangleIncidence {
    /// Build from `mesh` triangles; a trailing partial triangle and out-of-range
    /// indices are ignored.
    pub(crate) fn build(mesh: &MeshEditBuffers) -> Self {
        let vertex_count = mesh.vertices.len();
        let mut counts = vec![0_usize; vertex_count + 1];
        for tri in mesh.indices.as_chunks::<3>().0 {
            for &index in tri {
                let vertex = index as usize;
                if vertex < vertex_count {
                    counts[vertex + 1] += 1;
                }
            }
        }
        for slot in 1..counts.len() {
            counts[slot] += counts[slot - 1];
        }
        let mut data = vec![0_usize; *counts.last().unwrap_or(&0)];
        let mut cursor = counts.clone();
        for (triangle, tri) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
            for &index in tri {
                let vertex = index as usize;
                if vertex < vertex_count {
                    data[cursor[vertex]] = triangle;
                    cursor[vertex] += 1;
                }
            }
        }
        Self {
            offsets: counts,
            data,
        }
    }

    /// Triangle slots that use `vertex`, ascending; empty when `vertex` is out of range.
    pub(crate) fn triangles_of(&self, vertex: usize) -> &[usize] {
        if vertex >= self.offsets.len().saturating_sub(1) {
            return &[];
        }
        &self.data[self.offsets[vertex]..self.offsets[vertex + 1]]
    }
}

const GUARD_RING_DEPTH: usize = 2;

pub(crate) fn build_vertex_adjacency(mesh: &MeshEditBuffers) -> Vec<Vec<usize>> {
    let mut adjacency: Vec<Vec<usize>> = vec![Vec::new(); mesh.vertices.len()];
    for triangle in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = [
            triangle[0] as usize,
            triangle[1] as usize,
            triangle[2] as usize,
        ];
        for (u, v) in [(a, b), (b, c), (c, a)] {
            if u < adjacency.len() && v < adjacency.len() {
                adjacency[u].push(v);
                adjacency[v].push(u);
            }
        }
    }
    for neighbors in &mut adjacency {
        neighbors.sort_unstable();
        neighbors.dedup();
    }
    adjacency
}

pub(crate) fn rim_neighbourhood(
    boundary_loop: &[usize],
    adjacency: &[Vec<usize>],
) -> HashSet<usize> {
    let mut seen: HashSet<usize> = boundary_loop.iter().copied().collect();
    let mut frontier: Vec<usize> = boundary_loop.to_vec();
    for _ in 0..GUARD_RING_DEPTH {
        let mut next: Vec<usize> = Vec::new();
        for &vertex in &frontier {
            let Some(neighbors) = adjacency.get(vertex) else {
                continue;
            };
            for &neighbor in neighbors {
                if seen.insert(neighbor) {
                    next.push(neighbor);
                }
            }
        }
        frontier = next;
    }
    seen
}

/// One `RimSupport` per rim edge from its first owning triangle, else default.
pub(crate) fn rim_outside_support(
    mesh: &MeshEditBuffers,
    boundary_loop: &[usize],
    incidence: &VertexTriangleIncidence,
) -> Vec<RimSupport> {
    let position = |vertex: usize| {
        mesh.vertices
            .get(vertex)
            .map(|vertex| Vec3::from_array(vertex.position))
    };
    let loop_len = boundary_loop.len();
    (0..loop_len)
        .map(|index| {
            let (from, to) = (boundary_loop[index], boundary_loop[(index + 1) % loop_len]);
            let apex = incidence.triangles_of(from).iter().find_map(|&triangle| {
                let corners = mesh.indices.get(triangle * 3..triangle * 3 + 3)?;
                (0..3)
                    .find(|&corner| {
                        corners[corner] as usize == from && corners[(corner + 1) % 3] as usize == to
                    })
                    .map(|corner| corners[(corner + 2) % 3] as usize)
            });
            match (position(from), position(to), apex.and_then(position)) {
                (Some(from), Some(to), Some(apex)) => RimSupport::across(from, to, apex),
                _ => RimSupport::default(),
            }
        })
        .collect()
}

pub(crate) fn rim_taken_triangles(
    mesh: &MeshEditBuffers,
    boundary_loop: &[usize],
    incidence: &VertexTriangleIncidence,
) -> TakenTriangles {
    let local_of: HashMap<usize, usize> = boundary_loop
        .iter()
        .enumerate()
        .map(|(local, &vertex)| (vertex, local))
        .collect();
    let mut taken = TakenTriangles::new();
    for &rim_vertex in boundary_loop {
        for &triangle in incidence.triangles_of(rim_vertex) {
            let Some(corners) = mesh.indices.get(triangle * 3..triangle * 3 + 3) else {
                continue;
            };
            let on_rim = [corners[0], corners[1], corners[2]]
                .map(|corner| local_of.get(&(corner as usize)).copied());
            if let [Some(a), Some(b), Some(c)] = on_rim {
                let mut triple = [a, b, c];
                triple.sort_unstable();
                taken.insert(triple);
            }
        }
    }
    taken
}

#[cfg(test)]
mod tests;
