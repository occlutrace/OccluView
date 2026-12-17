//! Boundary maps and rim walking over triangle indices, with coincident-rim splitting.

use std::collections::{HashMap, HashSet};

use glam::Vec3;

use crate::topology::adjacency::vertex_index;
use crate::topology::canonical_position_key;
use crate::{MeshEditBuffers, MeshEditError};

pub(crate) type BoundaryNextMap = HashMap<usize, usize>;

/// Directed edge to owning triangle index, sorted by edge; a repeat keeps the highest index.
pub(crate) struct DirectedEdgeOwners {
    edges: Vec<(u64, u32)>,
}

impl DirectedEdgeOwners {
    fn key(from: usize, to: usize) -> u64 {
        ((from as u64) << 32) | (to as u64 & 0xffff_ffff)
    }

    fn from_mesh(mesh: &MeshEditBuffers) -> Result<Self, MeshEditError> {
        let mut edges = Vec::with_capacity(mesh.triangle_count() * 3);
        for (triangle_index, triangle) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
            let [a, b, c] = triangle_vertices_as_usize(triangle, triangle_index)?;
            let owner = u32::try_from(triangle_index).unwrap_or(u32::MAX);
            for (from, to) in [(a, b), (b, c), (c, a)] {
                edges.push((Self::key(from, to), owner));
            }
        }
        // Stable sort: equal keys keep triangle order, so the last duplicate keeps
        // the highest triangle index.
        edges.sort_by_key(|(key, _)| *key);
        let mut deduped: Vec<(u64, u32)> = Vec::with_capacity(edges.len());
        for entry in edges {
            match deduped.last_mut() {
                Some(last) if last.0 == entry.0 => last.1 = entry.1,
                _ => deduped.push(entry),
            }
        }
        Ok(Self { edges: deduped })
    }

    pub(crate) fn owner(&self, from: usize, to: usize) -> Option<usize> {
        let key = Self::key(from, to);
        self.edges
            .binary_search_by_key(&key, |(key, _)| *key)
            .ok()
            .and_then(|at| self.edges.get(at))
            .map(|(_, owner)| *owner as usize)
    }

    fn contains(&self, from: usize, to: usize) -> bool {
        self.edges
            .binary_search_by_key(&Self::key(from, to), |(key, _)| *key)
            .is_ok()
    }

    fn iter(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.edges.iter().map(|(key, _)| {
            let from = usize::try_from(key >> 32).unwrap_or(usize::MAX);
            let to = usize::try_from(key & 0xffff_ffff).unwrap_or(usize::MAX);
            (from, to)
        })
    }
}

/// One boundary walk: a closed `Rim` or an `Open` chain that stopped early.
pub(crate) enum BoundaryWalk {
    Rim(Vec<usize>),
    Open { path: Vec<usize>, stopped_at: usize },
}

pub(crate) fn vertex_position(
    mesh: &MeshEditBuffers,
    vertex_index: usize,
) -> Result<Vec3, MeshEditError> {
    mesh.vertices
        .get(vertex_index)
        .map(|vertex| Vec3::from_array(vertex.position))
        .ok_or_else(|| MeshEditError::MalformedMesh {
            reason: format!(
                "boundary loop vertex index {vertex_index} is out of range for vertex_count {}",
                mesh.vertices.len()
            ),
        })
}

/// Follow the boundary chain from `start` until it closes; every touched vertex enters `visited`.
pub(crate) fn walk_boundary_loop(
    start: usize,
    next_boundary_vertex: &BoundaryNextMap,
    vertex_count: usize,
    visited: &mut HashSet<usize>,
) -> BoundaryWalk {
    let mut path = Vec::new();
    let mut current = start;
    loop {
        if visited.contains(&current) {
            if path.first() == Some(&current) {
                return BoundaryWalk::Rim(path);
            }
            return BoundaryWalk::Open {
                path,
                stopped_at: current,
            };
        }
        visited.insert(current);
        path.push(current);
        let Some(&next) = next_boundary_vertex.get(&current) else {
            return BoundaryWalk::Open {
                path,
                stopped_at: current,
            };
        };
        if next == start {
            return BoundaryWalk::Rim(path);
        }
        current = next;
        if path.len() > vertex_count + 1 {
            return BoundaryWalk::Open {
                path,
                stopped_at: current,
            };
        }
    }
}

/// Split a rim at bit-identical positions when both sides keep at least three edges;
/// parts sort by their first vertex id.
pub(crate) fn split_loop_at_coincident_positions(
    mesh: &MeshEditBuffers,
    boundary_loop: Vec<usize>,
) -> Vec<Vec<usize>> {
    let mut pending = vec![boundary_loop];
    let mut finished = Vec::new();
    while let Some(current) = pending.pop() {
        match first_valid_coincident_pair(mesh, &current) {
            Some((first, second)) => {
                let inner: Vec<usize> = current[first..=second].to_vec();
                let mut outer: Vec<usize> = current[second..].to_vec();
                outer.extend_from_slice(&current[..=first]);
                pending.push(inner);
                pending.push(outer);
            }
            None => finished.push(current),
        }
    }
    finished.sort_by_key(|part| part.first().copied().unwrap_or(usize::MAX));
    finished
}

fn first_valid_coincident_pair(
    mesh: &MeshEditBuffers,
    boundary_loop: &[usize],
) -> Option<(usize, usize)> {
    let len = boundary_loop.len();
    if len < 6 {
        return None;
    }
    let mut keyed: Vec<([u32; 3], usize)> = Vec::with_capacity(len);
    for (slot, &vertex) in boundary_loop.iter().enumerate() {
        let position = mesh.vertices.get(vertex)?.position;
        keyed.push((canonical_position_key(position), slot));
    }
    keyed.sort_unstable();
    let mut best: Option<(usize, usize)> = None;
    let mut run_start = 0;
    while run_start < keyed.len() {
        let mut run_end = run_start + 1;
        while run_end < keyed.len() && keyed[run_end].0 == keyed[run_start].0 {
            run_end += 1;
        }
        if run_end - run_start > 1 {
            let mut slots: Vec<usize> = keyed[run_start..run_end]
                .iter()
                .map(|&(_, slot)| slot)
                .collect();
            slots.sort_unstable();
            for (first_index, &first) in slots.iter().enumerate() {
                for &second in &slots[first_index + 1..] {
                    let inner_edges = second - first;
                    if inner_edges < 3 {
                        continue;
                    }
                    let outer_edges = len - inner_edges;
                    if outer_edges < 3 {
                        break;
                    }
                    if best.is_none_or(|current| (first, second) < current) {
                        best = Some((first, second));
                    }
                    break;
                }
            }
        }
        run_start = run_end;
    }
    best
}

/// Boundary successor map, directed edge owners, and sorted unique boundary start vertices.
pub(crate) fn build_boundary_maps(
    mesh: &MeshEditBuffers,
) -> Result<(BoundaryNextMap, DirectedEdgeOwners, Vec<usize>), MeshEditError> {
    let owner_by_edge = DirectedEdgeOwners::from_mesh(mesh)?;

    let mut boundary_edges = Vec::new();
    let mut out_degree: HashMap<usize, usize> = HashMap::new();
    let mut in_degree: HashMap<usize, usize> = HashMap::new();
    for (a, b) in owner_by_edge.iter() {
        if !owner_by_edge.contains(b, a) {
            boundary_edges.push((a, b));
            *out_degree.entry(a).or_default() += 1;
            *in_degree.entry(b).or_default() += 1;
        }
    }

    // Only one-in-one-out vertices get a successor, so walks dead-end at junctions.
    let is_manifold_boundary =
        |vertex: usize| out_degree.get(&vertex) == Some(&1) && in_degree.get(&vertex) == Some(&1);

    let mut next_boundary_vertex = HashMap::new();
    let mut boundary_starts = Vec::new();
    for &(a, b) in &boundary_edges {
        if is_manifold_boundary(a) {
            next_boundary_vertex.insert(a, b);
        }
        boundary_starts.push(a);
    }
    boundary_starts.sort_unstable();
    boundary_starts.dedup();

    Ok((next_boundary_vertex, owner_by_edge, boundary_starts))
}

fn triangle_vertices_as_usize(
    triangle: &[u32],
    triangle_index: usize,
) -> Result<[usize; 3], MeshEditError> {
    Ok([
        vertex_index(triangle[0], triangle_index * 3)?,
        vertex_index(triangle[1], triangle_index * 3 + 1)?,
        vertex_index(triangle[2], triangle_index * 3 + 2)?,
    ])
}

#[cfg(test)]
mod tests;
