//! Compacts surviving vertices into dense storage and remaps triangle indices.
//! Removes unreferenced vertices, failing on malformed indices or removed vertices.

use crate::topology::adjacency::vertex_index;
use crate::{EditVertex, MeshEditBuffers, MeshEditError};

/// Copy `surviving_vertex_indices` into a dense buffer with an old-to-new `remap`.
///
/// # Errors
/// [`MeshEditError::MalformedMesh`] on an out-of-range index or a count above `u32::MAX`.
pub fn copy_surviving_vertices(
    vertices: &[EditVertex],
    surviving_vertex_indices: &[usize],
) -> Result<(Vec<EditVertex>, Vec<Option<u32>>), MeshEditError> {
    let mut copied_vertices = Vec::with_capacity(surviving_vertex_indices.len());
    let mut remap = vec![None; vertices.len()];

    for (new_index, &old_index) in surviving_vertex_indices.iter().enumerate() {
        let vertex = vertices
            .get(old_index)
            .ok_or_else(|| MeshEditError::MalformedMesh {
                reason: format!(
                    "surviving vertex index {old_index} is out of range for vertex_count {}",
                    vertices.len()
                ),
            })?;
        copied_vertices.push(*vertex);
        let new_index = u32::try_from(new_index).map_err(|_| MeshEditError::MalformedMesh {
            reason: "remapped vertex count exceeds u32::MAX".to_string(),
        })?;
        remap[old_index] = Some(new_index);
    }

    Ok((copied_vertices, remap))
}

/// Remap triangle indices through `vertex_remap`.
///
/// # Errors
/// [`MeshEditError::MalformedMesh`] on an out-of-range index or a removed vertex.
pub fn remap_triangle_indices(
    indices: &[u32],
    vertex_remap: &[Option<u32>],
) -> Result<Vec<u32>, MeshEditError> {
    let mut remapped = Vec::with_capacity(indices.len());
    for (tri_index, &index) in indices.iter().enumerate() {
        let old_index = vertex_index(index, tri_index)?;
        let new_index = vertex_remap
            .get(old_index)
            .and_then(|slot| *slot)
            .ok_or_else(|| MeshEditError::MalformedMesh {
                reason: format!(
                    "triangle index {index} at position {tri_index} refers to a removed vertex"
                ),
            })?;
        remapped.push(new_index);
    }
    Ok(remapped)
}

pub(crate) fn remove_unreferenced_vertices(
    mesh: &mut MeshEditBuffers,
) -> Result<usize, MeshEditError> {
    let mut referenced = vec![false; mesh.vertices.len()];
    for (position, &index) in mesh.indices.iter().enumerate() {
        let slot =
            referenced
                .get_mut(index as usize)
                .ok_or_else(|| MeshEditError::MalformedMesh {
                    reason: format!(
                        "index {index} at position {position} is out of range for vertex_count {}",
                        mesh.vertices.len()
                    ),
                })?;
        *slot = true;
    }
    let survivors: Vec<usize> = referenced
        .iter()
        .enumerate()
        .filter_map(|(index, is_referenced)| is_referenced.then_some(index))
        .collect();
    let removed = mesh.vertices.len() - survivors.len();
    if survivors.len() == mesh.vertices.len() {
        return Ok(removed);
    }
    let (vertices, remap) = copy_surviving_vertices(&mesh.vertices, &survivors)?;
    mesh.indices = remap_triangle_indices(&mesh.indices, &remap)?;
    mesh.vertices = vertices;
    Ok(removed)
}
