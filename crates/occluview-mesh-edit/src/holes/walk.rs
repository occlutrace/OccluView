//! Boundary-loop discovery: directed-edge owners, successor maps and rim walking,
//! including the split of loops that touch themselves at bit-identical positions.
//! Ear-clip capping lives in `holes::earclip` and `holes::cap_emit`; orchestration in `holes.rs`.

use std::collections::{HashMap, HashSet};

use crate::adjacency::vertex_index;
use crate::{MeshEditBuffers, MeshEditError};

/// Successor along the boundary of a vertex with one boundary edge in and one out.
pub(crate) type BoundaryNextMap = HashMap<usize, usize>;

/// Directed edges packed into one `u64` key, each with the highest triangle index that uses it.
pub(crate) struct DirectedEdgeOwners {
    edges: Vec<(u64, u32)>,
}

impl DirectedEdgeOwners {
    fn key(from: usize, to: usize) -> u64 {
        ((from as u64) << 32) | (to as u64 & 0xffff_ffff)
    }

    pub(crate) fn from_mesh(mesh: &MeshEditBuffers) -> Result<Self, MeshEditError> {
        let mut edges = Vec::with_capacity(mesh.triangle_count() * 3);
        for (triangle_index, triangle) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
            let [a, b, c] = triangle_vertices_as_usize(triangle, triangle_index)?;
            let owner = u32::try_from(triangle_index).unwrap_or(u32::MAX);
            for (from, to) in [(a, b), (b, c), (c, a)] {
                edges.push((Self::key(from, to), owner));
            }
        }
        // Stable sort keeps the last duplicate, so a directed edge used twice keeps the
        // higher triangle index as owner.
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

    /// Out- and in-degree of every vertex over the boundary edges.
    fn boundary_degrees(&self) -> (HashMap<usize, usize>, HashMap<usize, usize>) {
        let mut out_degree: HashMap<usize, usize> = HashMap::new();
        let mut in_degree: HashMap<usize, usize> = HashMap::new();
        for (from, to) in self.iter() {
            if !self.contains(to, from) {
                *out_degree.entry(from).or_default() += 1;
                *in_degree.entry(to).or_default() += 1;
            }
        }
        (out_degree, in_degree)
    }

    /// Vertices whose boundary out-degree or in-degree is greater than one.
    pub(crate) fn boundary_junction_vertices(&self) -> HashSet<usize> {
        let (out_degree, in_degree) = self.boundary_degrees();
        out_degree
            .iter()
            .chain(in_degree.iter())
            .filter(|(_, &degree)| degree > 1)
            .map(|(&vertex, _)| vertex)
            .collect()
    }
}

/// A boundary walk: a closed `Rim` of vertices in walk order, or the `path` reached before
/// stopping at `stopped_at`, a junction or a vertex already in `visited`.
pub(crate) enum BoundaryWalk {
    Rim(Vec<usize>),
    Open { path: Vec<usize>, stopped_at: usize },
}

/// Follow the boundary chain from `start` until it closes; every vertex of a returned path
/// enters `visited`. `Open` stops at a junction or at a vertex already in `visited`; the
/// length bound below is defensive, because those pushes already keep `path` duplicate-free.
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

/// Split a rim at two bit-identical positions, so overlapping rims cap separately; parts are
/// returned sorted by their first vertex.
pub(crate) fn split_loop_at_coincident_positions(
    mesh: &MeshEditBuffers,
    boundary_loop: Vec<usize>,
) -> Vec<Vec<usize>> {
    let mut pending = vec![boundary_loop];
    let mut finished = Vec::new();
    // Both parts are strictly shorter; after 10,000 iterations remaining loops stay unsplit.
    let mut rounds = 0_usize;
    while let Some(current) = pending.pop() {
        rounds += 1;
        if rounds > 10_000 {
            finished.push(current);
            continue;
        }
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

/// Smallest pair of slots whose positions have equal `f32` bits, adjacent within a run of
/// equal positions and at least three edges apart on both sides.
/// A slot naming a vertex outside the mesh also yields `None`.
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
        keyed.push((position.map(f32::to_bits), slot));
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
            for pair in slots.windows(2) {
                let (first, second) = (pair[0], pair[1]);
                let inner_edges = second - first;
                let outer_edges = len - inner_edges;
                if inner_edges >= 3
                    && outer_edges >= 3
                    && best.is_none_or(|current| (first, second) < current)
                {
                    best = Some((first, second));
                }
            }
        }
        run_start = run_end;
    }
    best
}

/// Boundary edges of `mesh` as `(successor map, directed-edge owners, sorted start vertices)`.
pub(crate) fn build_boundary_maps(
    mesh: &MeshEditBuffers,
) -> Result<(BoundaryNextMap, DirectedEdgeOwners, Vec<usize>), MeshEditError> {
    let owner_by_edge = DirectedEdgeOwners::from_mesh(mesh)?;
    let (out_degree, in_degree) = owner_by_edge.boundary_degrees();

    let mut boundary_edges = Vec::new();
    for (a, b) in owner_by_edge.iter() {
        if !owner_by_edge.contains(b, a) {
            boundary_edges.push((a, b));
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
    use super::split_loop_at_coincident_positions;
    use crate::{EditVertex, MeshEditBuffers, MeshTopology};

    fn mesh_at(positions: &[[f32; 3]]) -> MeshEditBuffers {
        MeshEditBuffers {
            vertices: positions
                .iter()
                .map(|&position| EditVertex::at(position))
                .collect(),
            indices: Vec::new(),
            topology: MeshTopology::TriangleMesh,
        }
    }

    #[test]
    fn coincident_rim_splits_only_when_both_sides_keep_three_edges() {
        let mesh = mesh_at(&[
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [2.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 2.0, 0.0],
        ]);
        assert_eq!(
            split_loop_at_coincident_positions(&mesh, vec![0, 1, 2, 3, 4, 5, 6, 7]),
            vec![vec![1, 2, 3, 4, 5], vec![5, 6, 7, 0, 1]]
        );

        let mesh = mesh_at(&[
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 2.0, 0.0],
            [0.0, 3.0, 0.0],
        ]);
        assert_eq!(
            split_loop_at_coincident_positions(&mesh, vec![0, 1, 2, 3, 4, 5]),
            vec![vec![0, 1, 2, 3, 4, 5]]
        );
    }
}
