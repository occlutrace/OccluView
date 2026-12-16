//! Inverts selected or all triangle winding and recomputes vertex normals.
//! Rejects point clouds, mismatched selections and inconsistent buffers without partial output.

use super::{
    FaceSelection, MeshEditBuffers, MeshEditError, MeshEditReport, MeshEditResult,
    recompute_all_normals, validate_face_edit_buffers, validate_selection_against_triangle_count,
};

/// Flip the selected triangles' winding, or all when `selection` is `None`; recomputes normals.
///
/// # Errors
/// Fails on point clouds, mismatched selection length, or inconsistent buffers.
pub fn invert_orientation(
    mesh: &MeshEditBuffers,
    selection: Option<&FaceSelection>,
) -> Result<MeshEditResult, MeshEditError> {
    validate_face_edit_buffers(mesh.topology, &mesh.vertices, &mesh.indices)?;
    if let Some(selection) = selection {
        validate_selection_against_triangle_count(mesh.triangle_count(), selection)?;
    }

    let input_vertices = mesh.vertices.len();
    let input_triangles = mesh.triangle_count();

    let mut vertices = mesh.vertices.clone();
    let mut indices = mesh.indices.clone();
    for (triangle_index, triangle) in indices.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let should_flip = selection.is_none_or(|selection| selection.as_slice()[triangle_index]);
        if should_flip {
            triangle.swap(1, 2);
        }
    }

    recompute_all_normals(&mut vertices, &indices)?;

    let report = MeshEditReport {
        input_vertices,
        input_triangles,
        output_vertices: vertices.len(),
        output_triangles: indices.len() / 3,
        removed_triangles: 0,
        filled_holes: 0,
        skipped_border_rims: 0,
        skipped_oversize_rims: 0,
        skipped_damaged_rims: 0,
        skipped_partial_rims: 0,
        healed_rims: 0,
        warnings: Vec::new(),
    };

    Ok(MeshEditResult {
        mesh: MeshEditBuffers {
            vertices,
            indices,
            topology: mesh.topology,
        },
        report,
    })
}
