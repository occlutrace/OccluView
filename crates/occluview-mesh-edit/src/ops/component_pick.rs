//! Component lookup for a selected face.

use crate::{
    FaceSelection, MeshEditBuffers, MeshEditError, selected_connected_components,
    validate_face_edit_buffers,
};

/// Ascending triangle indices of the component owning `triangle_index`; `Ok(None)` if absent.
///
/// # Errors
/// [`MeshEditError::UnsupportedPointCloud`] for point clouds,
/// [`MeshEditError::MalformedMesh`] for inconsistent buffers.
pub fn component_at_triangle(
    mesh: &MeshEditBuffers,
    triangle_index: usize,
) -> Result<Option<Vec<usize>>, MeshEditError> {
    validate_face_edit_buffers(mesh.topology, &mesh.vertices, &mesh.indices)?;

    let triangle_count = mesh.triangle_count();
    if triangle_index >= triangle_count {
        return Ok(None);
    }

    let selection = FaceSelection::new(vec![true; triangle_count]);
    let components = selected_connected_components(mesh, &selection)?;
    Ok(components
        .into_iter()
        .find(|component| component.binary_search(&triangle_index).is_ok()))
}

#[cfg(test)]
mod tests;
