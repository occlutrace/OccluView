//! Rejects malformed mesh data, point clouds, invalid selections and invalid edit options.
//! Also checks finite vertex positions for edit pipelines.

use crate::topology::adjacency::vertex_index;
use crate::{EditVertex, FaceSelection, MeshEditError, MeshEditOptions, MeshTopology};

/// Validate raw triangle mesh data.
///
/// # Errors
/// [`MeshEditError::MalformedMesh`] when the index count is not a multiple of three
/// or an index is out of range.
pub fn validate_triangle_mesh_data(
    vertices: &[EditVertex],
    indices: &[u32],
) -> Result<(), MeshEditError> {
    if !indices.len().is_multiple_of(3) {
        return Err(MeshEditError::MalformedMesh {
            reason: format!("index count {} is not a multiple of 3", indices.len()),
        });
    }

    let vertex_count = vertices.len();
    for (at_index, &value) in indices.iter().enumerate() {
        let index = vertex_index(value, at_index)?;
        if index >= vertex_count {
            return Err(MeshEditError::MalformedMesh {
                reason: format!(
                    "index {value} at position {at_index} is out of range for vertex_count {vertex_count}"
                ),
            });
        }
    }

    Ok(())
}

/// Reject point clouds, then validate triangle data.
///
/// # Errors
/// [`MeshEditError::UnsupportedPointCloud`] for a point cloud,
/// [`MeshEditError::MalformedMesh`] for malformed triangle data.
pub fn validate_face_edit_buffers(
    topology: MeshTopology,
    vertices: &[EditVertex],
    indices: &[u32],
) -> Result<(), MeshEditError> {
    if topology == MeshTopology::PointCloud {
        return Err(MeshEditError::UnsupportedPointCloud);
    }
    validate_triangle_mesh_data(vertices, indices)
}

/// Require one selection entry per triangle.
///
/// # Errors
/// [`MeshEditError::InvalidSelectionLength`] when the length differs from `triangle_count`.
pub fn validate_selection_against_triangle_count(
    triangle_count: usize,
    selection: &FaceSelection,
) -> Result<(), MeshEditError> {
    selection.validate_for_triangle_count(triangle_count)
}

/// Validate mesh edit options and return them unchanged.
///
/// # Errors
/// [`MeshEditError::InvalidOptions`] for a zero boundary-loop limit or a
/// non-positive or non-finite rim perimeter.
pub fn validate_mesh_edit_options(
    options: MeshEditOptions,
) -> Result<MeshEditOptions, MeshEditError> {
    options.validate()
}

pub(crate) fn validate_finite_positions(vertices: &[EditVertex]) -> Result<(), MeshEditError> {
    if let Some((index, _)) = vertices
        .iter()
        .enumerate()
        .find(|(_, vertex)| vertex.position.iter().any(|value| !value.is_finite()))
    {
        return Err(MeshEditError::MalformedMesh {
            reason: format!("vertex {index} has a non-finite position"),
        });
    }
    Ok(())
}
