use super::adjacency::vertex_index;
use super::{EditVertex, MeshEditBuffers, MeshEditError};

/// Copy surviving vertices into a dense buffer without welding; errors on an out-of-range index.
///
/// # Errors
///
/// Returns [`MeshEditError::MalformedMesh`] when a surviving index is out of range or the remapped count exceeds `u32::MAX`.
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

/// Remap triangle indices; errors when an index points to a removed or out-of-range vertex.
///
/// # Errors
///
/// Returns [`MeshEditError::MalformedMesh`] when an index is out of range or names a removed vertex.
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

/// Drop vertices that no triangle references and return the number removed.
/// Errors when a surviving index or the remap is out of range.
pub(crate) fn remove_unreferenced_vertices(
    mesh: &mut MeshEditBuffers,
) -> Result<usize, MeshEditError> {
    let mut referenced = vec![false; mesh.vertices.len()];
    for &index in &mesh.indices {
        if let Some(slot) = referenced.get_mut(index as usize) {
            *slot = true;
        }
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
