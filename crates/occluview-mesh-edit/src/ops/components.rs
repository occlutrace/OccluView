//! Edge-connected component labeling for selected mesh faces.

use crate::{
    FaceSelection, MeshEditBuffers, MeshEditError, topology::weld_soup_topology,
    validate_face_edit_buffers, validate_selection_against_triangle_count,
};

/// Split selected triangles into edge-connected components.
/// Soup input is welded first; triangles joined only at a vertex stay separate,
/// and output is ascending.
///
/// # Errors
/// Fails on point clouds, malformed triangles, or a mismatched selection.
pub fn selected_connected_components(
    mesh: &MeshEditBuffers,
    selection: &FaceSelection,
) -> Result<Vec<Vec<usize>>, MeshEditError> {
    validate_face_edit_buffers(mesh.topology, &mesh.vertices, &mesh.indices)?;
    validate_selection_against_triangle_count(mesh.triangle_count(), selection)?;

    let triangle_count = mesh.triangle_count();
    if triangle_count == 0 || selection.selected_count() == 0 {
        return Ok(Vec::new());
    }

    let welded = weld_soup_topology(mesh)?;
    let indices: &[u32] = welded
        .as_ref()
        .map_or(mesh.indices.as_slice(), |w| &w.indices);

    // Size the union-find to the selection, not the mesh.
    let dense: Vec<usize> = selection
        .as_slice()
        .iter()
        .enumerate()
        .filter_map(|(triangle, &selected)| selected.then_some(triangle))
        .collect();

    let mut union_find = UnionFind::new(dense.len());
    union_shared_edges(indices, &dense, &mut union_find)?;
    Ok(group_by_root(&dense, &mut union_find))
}

fn union_shared_edges(
    indices: &[u32],
    dense: &[usize],
    union_find: &mut UnionFind,
) -> Result<(), MeshEditError> {
    let mut edges: Vec<(u64, usize)> = Vec::with_capacity(dense.len() * 3);
    for (dense_id, &triangle) in dense.iter().enumerate() {
        let corners = indices.get(triangle * 3..triangle * 3 + 3).ok_or_else(|| {
            MeshEditError::MalformedMesh {
                reason: format!("triangle {triangle} is out of range for the index buffer"),
            }
        })?;
        for (a, b) in [
            (corners[0], corners[1]),
            (corners[1], corners[2]),
            (corners[2], corners[0]),
        ] {
            edges.push((packed_edge_key(a, b), dense_id));
        }
    }

    edges.sort_unstable();

    let mut run_start = 0;
    while run_start < edges.len() {
        let (key, anchor) = edges[run_start];
        let mut cursor = run_start + 1;
        while cursor < edges.len() && edges[cursor].0 == key {
            union_find.union(anchor, edges[cursor].1);
            cursor += 1;
        }
        run_start = cursor;
    }
    Ok(())
}

fn group_by_root(dense: &[usize], union_find: &mut UnionFind) -> Vec<Vec<usize>> {
    let mut root_slot = vec![usize::MAX; dense.len()];
    let mut components: Vec<Vec<usize>> = Vec::new();
    for (dense_id, &triangle) in dense.iter().enumerate() {
        let root = union_find.find(dense_id);
        let slot = if root_slot[root] == usize::MAX {
            let slot = components.len();
            root_slot[root] = slot;
            components.push(Vec::new());
            slot
        } else {
            root_slot[root]
        };
        components[slot].push(triangle);
    }
    components
}

fn packed_edge_key(a: u32, b: u32) -> u64 {
    let (lo, hi) = (a.min(b), a.max(b));
    (u64::from(lo) << 32) | u64::from(hi)
}

struct UnionFind {
    parent: Vec<usize>,
    size: Vec<usize>,
}

impl UnionFind {
    fn new(count: usize) -> Self {
        Self {
            parent: (0..count).collect(),
            size: vec![1; count],
        }
    }

    fn find(&mut self, mut node: usize) -> usize {
        while self.parent[node] != node {
            let grandparent = self.parent[self.parent[node]];
            self.parent[node] = grandparent;
            node = grandparent;
        }
        node
    }

    fn union(&mut self, a: usize, b: usize) {
        let (root_a, root_b) = (self.find(a), self.find(b));
        if root_a == root_b {
            return;
        }
        let (larger, smaller) = if self.size[root_a] >= self.size[root_b] {
            (root_a, root_b)
        } else {
            (root_b, root_a)
        };
        self.parent[smaller] = larger;
        self.size[larger] += self.size[smaller];
    }
}

#[cfg(test)]
mod tests;
