//! Cut and Separate executors. Cut moves the marked faces into a new layer
//! after the source. Separate makes one layer per selected connected
//! component, each taking the next layer tint. The unmarked remainder stays
//! in the source layer.

use std::collections::BTreeMap;

use occluview_core::{CoreError, Mesh, SceneMesh, Vertex};
use occluview_mesh_edit::FaceSelection;

use super::super::LayerContextAction;
use super::selection_ops::run_face_edit;

/// Maximum number of components one Separate may extract; a larger count is
/// refused.
pub(super) const MAX_SEPARATE_COMPONENTS: usize = 256;

/// Number of vertex indices that make up one triangle.
const VERTICES_PER_TRIANGLE: usize = 3;

pub(super) struct SeparatedMeshes {
    pub(super) remainder: Mesh,
    pub(super) components: Vec<Mesh>,
}

/// Partition source into the remainder and one mesh per component in one pass.
pub(super) fn split_selection_into_meshes(
    source: &Mesh,
    components: &[Vec<usize>],
) -> Result<SeparatedMeshes, CoreError> {
    let source_vertices = source.vertices();
    let source_indices = source.indices();
    let triangle_count = source.triangle_count();

    let remainder_bucket = components.len();
    let bucket_count = components.len() + 1;
    let mut bucket_of_triangle = vec![remainder_bucket; triangle_count];
    for (component_id, component) in components.iter().enumerate() {
        for &triangle in component {
            let slot = bucket_of_triangle.get_mut(triangle).ok_or_else(|| {
                CoreError::Geometry(format!("component triangle {triangle} is out of range"))
            })?;
            if *slot != remainder_bucket {
                return Err(CoreError::Geometry(format!(
                    "triangle {triangle} belongs to multiple component entries"
                )));
            }
            *slot = component_id;
        }
    }

    // Per bucket, the index each source vertex was copied to.
    let mut local: Vec<BTreeMap<usize, u32>> = vec![BTreeMap::new(); bucket_count];
    let mut out_vertices: Vec<Vec<Vertex>> = vec![Vec::new(); bucket_count];
    let mut out_indices: Vec<Vec<u32>> = vec![Vec::new(); bucket_count];

    for (triangle, &bucket) in bucket_of_triangle.iter().enumerate() {
        let corners = source_indices
            .get(
                triangle * VERTICES_PER_TRIANGLE
                    ..triangle * VERTICES_PER_TRIANGLE + VERTICES_PER_TRIANGLE,
            )
            .ok_or_else(|| CoreError::Geometry(format!("triangle {triangle} is out of range")))?;
        for &raw in corners {
            let old = raw as usize;
            let assigned = if let Some(&index) = local[bucket].get(&old) {
                index
            } else {
                let local_index = u32::try_from(out_vertices[bucket].len()).map_err(|_| {
                    CoreError::Geometry("component vertex count exceeds u32".to_string())
                })?;
                let vertex = *source_vertices.get(old).ok_or_else(|| {
                    CoreError::Geometry(format!("vertex index {old} is out of range"))
                })?;
                local[bucket].insert(old, local_index);
                out_vertices[bucket].push(vertex);
                local_index
            };
            out_indices[bucket].push(assigned);
        }
    }

    let mut built = Vec::with_capacity(bucket_count);
    for (vertices, indices) in out_vertices.into_iter().zip(out_indices) {
        built.push(rebuild_mesh_with_metadata(source, vertices, indices)?);
    }
    let remainder = built
        .pop()
        .ok_or_else(|| CoreError::Geometry("missing remainder bucket".to_string()))?;
    Ok(SeparatedMeshes {
        remainder,
        components: built,
    })
}

/// Rebuild one part, keeping the source name and its texture when the part has UVs.
fn rebuild_mesh_with_metadata(
    source: &Mesh,
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
) -> Result<Mesh, CoreError> {
    let name = source.name().map(str::to_owned);
    let mut mesh = Mesh::new_like(source, name, vertices, indices)?;
    mesh.inherit_uv_channel(source);
    if let Some(texture) = source.texture()
        && mesh.has_uvs()
    {
        mesh.set_texture(texture.clone());
    }
    Ok(mesh)
}

pub(super) fn cut_selection_meshes(
    source: &SceneMesh,
    selection: &FaceSelection,
) -> Result<(Mesh, Mesh), CoreError> {
    let remainder = run_face_edit(
        &source.mesh,
        selection,
        LayerContextAction::DeleteSelectedFaces,
    )?;
    let extracted = run_face_edit(
        &source.mesh,
        selection,
        LayerContextAction::CropToSelectedFaces,
    )?;
    Ok((remainder.mesh, extracted.mesh))
}
