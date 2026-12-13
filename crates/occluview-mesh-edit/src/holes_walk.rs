//! Boundary-loop discovery and planar ear-clip capping for hole filling.
//!
//! This module owns the low-level rim machinery: turning boundary half-edges
//! into simple loops ([`build_boundary_maps`] + [`walk_boundary_loop`]) and
//! triangulating one loop with a watertight planar ear-clip fan
//! ([`ear_clip_cap`]). The orchestration (gates, refinement, rebuild) stays in
//! `holes.rs`.

use super::adjacency::vertex_index;
use super::{MeshEditBuffers, MeshEditError};
use std::collections::{HashMap, HashSet};

pub(crate) type BoundaryNextMap = HashMap<usize, usize>;

/// Every directed edge of a mesh, sorted with its owning triangle.
///
/// A packed `u64` key and binary search avoid duplicate hash tables. Vertex
/// indices are bounded by `Mesh::new` and fit in `u32`.
pub(crate) struct DirectedEdgeOwners {
    /// `(packed edge, owning triangle)`, sorted by key, one entry per edge.
    edges: Vec<(u64, u32)>,
}

impl DirectedEdgeOwners {
    /// Pack a directed edge into a sortable key.
    fn key(from: usize, to: usize) -> u64 {
        ((from as u64) << 32) | (to as u64 & 0xffff_ffff)
    }

    /// Collect the directed edges of `mesh`, last owner winning for a repeated
    /// edge.
    fn from_mesh(mesh: &MeshEditBuffers) -> Result<Self, MeshEditError> {
        let mut edges = Vec::with_capacity(mesh.triangle_count() * 3);
        for (triangle_index, triangle) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
            let [a, b, c] = triangle_vertices_as_usize(triangle, triangle_index)?;
            let owner = u32::try_from(triangle_index).unwrap_or(u32::MAX);
            for (from, to) in [(a, b), (b, c), (c, a)] {
                edges.push((Self::key(from, to), owner));
            }
        }
        // Stable, so equal keys keep the order they were pushed in and the
        // last of a run wins.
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

    /// The triangle owning the directed edge `from -> to`.
    pub(crate) fn owner(&self, from: usize, to: usize) -> Option<usize> {
        let key = Self::key(from, to);
        self.edges
            .binary_search_by_key(&key, |(key, _)| *key)
            .ok()
            .and_then(|at| self.edges.get(at))
            .map(|(_, owner)| *owner as usize)
    }

    /// Whether the directed edge `from -> to` exists.
    fn contains(&self, from: usize, to: usize) -> bool {
        self.edges
            .binary_search_by_key(&Self::key(from, to), |(key, _)| *key)
            .is_ok()
    }

    /// Every directed edge, in key order.
    fn iter(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.edges.iter().map(|(key, _)| {
            let from = usize::try_from(key >> 32).unwrap_or(usize::MAX);
            let to = usize::try_from(key & 0xffff_ffff).unwrap_or(usize::MAX);
            (from, to)
        })
    }
}

/// Where a walk along boundary half-edges ended.
pub(crate) enum BoundaryWalk {
    /// The chain closed back on its start: a simple rim, in ring order.
    Rim(Vec<usize>),
    /// The chain did not close. `path` is what it covered and `stopped_at`
    /// the vertex it could not get past: one without a successor, or one an
    /// earlier walk had already taken.
    Open { path: Vec<usize>, stopped_at: usize },
}

/// Follow the boundary half-edge chain from `start` until it closes back on
/// itself. Every touched vertex is recorded in `visited` whether it closes or
/// not, so later starts skip it.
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

/// Split a walked rim wherever it passes through two indices at the same exact
/// position, so a hole touching the scan border or another hole still caps its
/// own rim. Each sub-loop keeps both copies and is closed by the zero-length
/// edge between them, so its cap pairs every real boundary half-edge. A split
/// needs 3+ real edges on both sides. An unwelded seam whose twin is adjacent
/// stays whole.
pub(crate) fn split_loop_at_coincident_positions(
    mesh: &MeshEditBuffers,
    boundary_loop: Vec<usize>,
) -> Vec<Vec<usize>> {
    let mut pending = vec![boundary_loop];
    let mut finished = Vec::new();
    // Both parts are strictly shorter, so the split tree is finite; the round
    // cap keeps a pathological loop from monopolising the pass.
    let mut rounds = 0_usize;
    while let Some(current) = pending.pop() {
        rounds += 1;
        if rounds > 10_000 {
            finished.push(current);
            continue;
        }
        match first_valid_coincident_pair(mesh, &current) {
            Some((first, second)) => {
                // Inclusive on both sides: each part keeps the coincident
                // pair as its (zero-length) closing edge.
                let inner: Vec<usize> = current[first..=second].to_vec();
                let mut outer: Vec<usize> = current[second..].to_vec();
                outer.extend_from_slice(&current[..=first]);
                pending.push(inner);
                pending.push(outer);
            }
            None => finished.push(current),
        }
    }
    // Deterministic emit order: by first (lowest) original vertex index.
    finished.sort_by_key(|part| part.first().copied().unwrap_or(usize::MAX));
    finished
}

/// The first (lexicographically smallest) index pair `(i, j)` whose vertices
/// carry bitwise-identical positions and whose split keeps 3+ edges on both
/// sides. Sort-based, deterministic.
fn first_valid_coincident_pair(
    mesh: &MeshEditBuffers,
    boundary_loop: &[usize],
) -> Option<(usize, usize)> {
    let len = boundary_loop.len();
    if len < 6 {
        return None; // Both sides need >= 3 edges.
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

/// Boundary successor map, directed-edge owners, and the sorted list of
/// boundary start vertices for `mesh`. Fails with `MalformedMesh` on an
/// invalid triangle index.
pub(crate) fn build_boundary_maps(
    mesh: &MeshEditBuffers,
) -> Result<(BoundaryNextMap, DirectedEdgeOwners, Vec<usize>), MeshEditError> {
    let owner_by_edge = DirectedEdgeOwners::from_mesh(mesh)?;

    // Directed edges with no opposing twin are boundary half-edges. A clean
    // rim is a simple directed cycle: every boundary vertex has exactly one
    // outgoing and one incoming boundary half-edge.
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

    // A vertex with boundary in- or out-degree above one is a junction. Only
    // one-in-one-out vertices get a successor, so a walk that reaches a
    // junction dead-ends instead of merging rims. A marked region's cut edge
    // keeps its junctions: the cut is not a surface boundary.
    let is_manifold_boundary =
        |vertex: usize| out_degree.get(&vertex) == Some(&1) && in_degree.get(&vertex) == Some(&1);

    let mut next_boundary_vertex = HashMap::new();
    let mut boundary_starts = Vec::new();
    for &(a, b) in &boundary_edges {
        if is_manifold_boundary(a) {
            next_boundary_vertex.insert(a, b);
        }
        // Seed a start from every boundary source, manifold or not: a junction
        // source dead-ends immediately (no successor) and is surfaced as a
        // skipped loop, so pinched rims are never quietly dropped.
        boundary_starts.push(a);
    }
    // Sorted: fill order decides triangulation and the numbering of appended
    // vertices.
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

pub(crate) use crate::holes_earclip::{ear_clip_cap, push_cap_index, vertex_position};
