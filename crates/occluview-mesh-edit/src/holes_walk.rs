//! Boundary maps and rim walking over triangle indices, with coincident-rim splitting.

use std::collections::{HashMap, HashSet};

use glam::Vec3;

use super::adjacency::vertex_index;
use super::{MeshEditBuffers, MeshEditError};
use crate::topology::canonical_position_key;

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
mod tests {
    use super::{
        DirectedEdgeOwners, first_valid_coincident_pair, split_loop_at_coincident_positions,
    };
    use crate::{EditVertex, MeshEditBuffers};

    const RIM_VERTICES: usize = 20_000;

    fn nested_pair_mesh() -> MeshEditBuffers {
        let mut position_of: Vec<Option<usize>> = vec![None; RIM_VERTICES];
        let mut next_position = 0_usize;
        let order: Vec<usize> = (0..RIM_VERTICES).collect();
        assign_pairs(&order, &mut position_of, &mut next_position);
        let vertices = position_of
            .iter()
            .enumerate()
            .map(|(slot, position)| {
                let x = match position {
                    Some(position) => *position as f32,
                    None => -(slot as f32) - 0.5,
                };
                EditVertex::at([x, 0.0, 0.0])
            })
            .collect();
        MeshEditBuffers {
            vertices,
            ..MeshEditBuffers::default()
        }
    }

    fn assign_pairs(order: &[usize], position_of: &mut [Option<usize>], next_position: &mut usize) {
        let len = order.len();
        if len < 6 {
            return;
        }
        let mut chosen = None;
        for first in 1..len - 2 {
            if position_of[order[first]].is_some() {
                continue;
            }
            let mut second = (first + (len / 2).max(3)).min(len - 2);
            while second > first + 2 && position_of[order[second]].is_some() {
                second -= 1;
            }
            if second - first >= 3 && len - (second - first) >= 3 {
                chosen = Some((first, second));
                break;
            }
        }
        let Some((first, second)) = chosen else {
            return;
        };
        let position = *next_position;
        *next_position += 1;
        position_of[order[first]] = Some(position);
        position_of[order[second]] = Some(position);
        let inner = order[first..=second].to_vec();
        let mut outer = order[second..].to_vec();
        outer.extend_from_slice(&order[..=first]);
        assign_pairs(&inner, position_of, next_position);
        assign_pairs(&outer, position_of, next_position);
    }

    #[test]
    fn split_loop_splits_every_coincident_pair_on_a_ceiling_sized_rim() {
        let mesh = nested_pair_mesh();
        let parts = split_loop_at_coincident_positions(&mesh, (0..RIM_VERTICES).collect());
        assert!(parts.len() > 1, "the fixture must reach the splitter");
        for part in &parts {
            assert!(
                first_valid_coincident_pair(&mesh, part).is_none(),
                "a returned part still holds a coincident pair"
            );
        }
    }

    #[test]
    fn coincident_run_splits_on_non_adjacent_slots() {
        let mesh = MeshEditBuffers {
            vertices: vec![
                EditVertex::at([0.0, 0.0, 0.0]),
                EditVertex::at([1.0, 0.0, 0.0]),
                EditVertex::at([0.0, 0.0, 0.0]),
                EditVertex::at([0.0, 0.0, 0.0]),
                EditVertex::at([4.0, 0.0, 0.0]),
                EditVertex::at([5.0, 0.0, 0.0]),
            ],
            ..MeshEditBuffers::default()
        };
        let boundary_loop = vec![0, 1, 2, 3, 4, 5];
        assert_eq!(
            first_valid_coincident_pair(&mesh, &boundary_loop),
            Some((0, 3))
        );
    }

    #[test]
    fn coincident_pair_folds_signed_zero_positions() {
        let mesh = MeshEditBuffers {
            vertices: vec![
                EditVertex::at([-0.0, 0.0, 0.0]),
                EditVertex::at([1.0, 0.0, 0.0]),
                EditVertex::at([2.0, 0.0, 0.0]),
                EditVertex::at([0.0, 0.0, 0.0]),
                EditVertex::at([4.0, 0.0, 0.0]),
                EditVertex::at([5.0, 0.0, 0.0]),
            ],
            ..MeshEditBuffers::default()
        };
        let boundary_loop = vec![0, 1, 2, 3, 4, 5];
        assert_eq!(
            first_valid_coincident_pair(&mesh, &boundary_loop),
            Some((0, 3))
        );
    }

    #[test]
    fn repeated_directed_edge_keeps_the_highest_triangle_owner() {
        let mesh = MeshEditBuffers {
            indices: vec![0, 1, 2, 0, 1, 3],
            ..MeshEditBuffers::default()
        };
        let owners = DirectedEdgeOwners::from_mesh(&mesh).expect("indices fit in usize");
        assert_eq!(owners.owner(0, 1), Some(1));
    }
}
