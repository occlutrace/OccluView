//! Shared helpers for canonical undirected triangle edges and checked vertex index widening.

use super::MeshEditError;

/// Three undirected edge keys of `triangle`. Panics if it has fewer than three items.
pub(crate) fn triangle_edge_keys(triangle: &[u32]) -> [(u32, u32); 3] {
    let (a, b, c) = (triangle[0], triangle[1], triangle[2]);
    [
        (a.min(b), a.max(b)),
        (b.min(c), b.max(c)),
        (c.min(a), c.max(a)),
    ]
}

/// Convert `raw` to `usize`, naming `position` in the error.
pub(crate) fn vertex_index(raw: u32, position: usize) -> Result<usize, MeshEditError> {
    usize::try_from(raw).map_err(|_| MeshEditError::MalformedMesh {
        reason: format!("triangle index {raw} at position {position} does not fit in usize"),
    })
}
