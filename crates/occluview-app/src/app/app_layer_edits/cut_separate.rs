//! Cut and Separate executors. Separate computes connectivity on the welded
//! topology, then splits the marked area into one layer per connected component,
//! in ascending order of each component's lowest source-triangle index, stepping
//! the tint per part; the unselected remainder always stays a single layer. A
//! whole-mesh selection is refused upstream, and a fragment count past
//! MAX_SEPARATE_COMPONENTS is refused with a status that states the count.

use super::super::{EditModeController, LayerContextAction, LayerContextApply, Scene};
use super::selection_ops::run_face_edit;
use super::SelectedFaceEditContext;
use occluview_core::{CoreError, Mesh, SceneMesh, Vertex};
use occluview_mesh_edit::{selected_connected_components_in_mesh, FaceSelection};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Most layers one Separate may spawn; a larger fragment count is refused.
pub(super) const MAX_SEPARATE_COMPONENTS: usize = 256;

pub(super) fn apply_cut_selection_to_new_layer(
    scene: &mut Scene,
    context: SelectedFaceEditContext,
    selection: &FaceSelection,
    edit_mode: &mut EditModeController,
) -> Result<LayerContextApply, CoreError> {
    let Some(source_entry) = scene.meshes().get(context.index).cloned() else {
        let _ = edit_mode.finish_layer_edit_noop(context.token);
        return Ok(LayerContextApply::default());
    };
    if source_entry.id() != context.layer_id {
        let _ = edit_mode.finish_layer_edit_noop(context.token);
        return Ok(LayerContextApply::default());
    }

    let (remainder, extracted) = match cut_selection_meshes(&source_entry, selection) {
        Ok(meshes) => meshes,
        Err(error) => {
            let _ = edit_mode.finish_layer_edit_error(context.token, error.to_string());
            return Err(error);
        }
    };

    let Some(entry) = scene.meshes_mut().get_mut(context.index) else {
        let _ = edit_mode.finish_layer_edit_noop(context.token);
        return Ok(LayerContextApply::default());
    };
    if entry.id() != context.layer_id {
        let _ = edit_mode.finish_layer_edit_noop(context.token);
        return Ok(LayerContextApply::default());
    }

    entry.mesh = Arc::new(remainder);
    scene.insert(
        context.index + 1,
        clone_layer_with_mesh(&source_entry, extracted)
            .with_tint(crate::layer_actions::next_layer_tint(source_entry.tint)),
    );
    // Stamp the structural snapshot with this post-op id-set so a later undo
    // can refuse if a layer is appended/removed before it runs.
    let _ = edit_mode.finish_scene_edit_success(context.token, scene);
    Ok(structural_apply())
}

pub(super) fn apply_separate_selected_components(
    scene: &mut Scene,
    context: SelectedFaceEditContext,
    selection: &FaceSelection,
    edit_mode: &mut EditModeController,
) -> Result<LayerContextApply, CoreError> {
    let Some(source_entry) = scene.meshes().get(context.index).cloned() else {
        let _ = edit_mode.finish_layer_edit_noop(context.token);
        return Ok(LayerContextApply::default());
    };
    if source_entry.id() != context.layer_id {
        let _ = edit_mode.finish_layer_edit_noop(context.token);
        return Ok(LayerContextApply::default());
    }

    let components = match selected_connected_components_in_mesh(&source_entry.mesh, selection) {
        Ok(components) => components,
        Err(error) => {
            let _ = edit_mode.finish_layer_edit_error(context.token, error.to_string());
            return Err(error);
        }
    };
    if components.is_empty() {
        let _ = edit_mode.finish_layer_edit_noop(context.token);
        return Ok(LayerContextApply::default());
    }
    // A fragmented selection is refused here as well, so the direct executor is safe.
    if components.len() > MAX_SEPARATE_COMPONENTS {
        let _ = edit_mode.finish_layer_edit_noop(context.token);
        return Ok(LayerContextApply::default());
    }

    // One sweep shares a single vertex-remap pass across all output meshes.
    let split = match split_selection_into_meshes(&source_entry.mesh, &components) {
        Ok(split) => split,
        Err(error) => {
            let _ = edit_mode.finish_layer_edit_error(context.token, error.to_string());
            return Err(error);
        }
    };

    let Some(entry) = scene.meshes_mut().get_mut(context.index) else {
        let _ = edit_mode.finish_layer_edit_noop(context.token);
        return Ok(LayerContextApply::default());
    };
    if entry.id() != context.layer_id {
        let _ = edit_mode.finish_layer_edit_noop(context.token);
        return Ok(LayerContextApply::default());
    }

    entry.mesh = Arc::new(split.remainder);
    // Walk the palette so each part reads as its own layer.
    let mut part_tint = source_entry.tint;
    for (offset, mesh) in split.components.into_iter().enumerate() {
        part_tint = crate::layer_actions::next_layer_tint(part_tint);
        scene.insert(
            context.index + 1 + offset,
            clone_layer_with_mesh(&source_entry, mesh).with_tint(part_tint),
        );
    }
    // Stamp the structural snapshot with this post-op id-set so a later undo
    // can refuse if a layer is appended/removed before it runs.
    let _ = edit_mode.finish_scene_edit_success(context.token, scene);
    Ok(structural_apply())
}

/// The output of a single-pass Separate: the source layer's remainder plus one
/// extracted mesh per connected component of the selection, in component order.
pub(super) struct SeparatedMeshes {
    pub(super) remainder: Mesh,
    pub(super) components: Vec<Mesh>,
}

/// Partition source into the unselected remainder and one mesh per component in
/// one pass over the triangles. Each output mesh gets compact indices; vertex
/// attributes, the source name and (when the part has UVs) its texture carry over.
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

    // local[bucket][v] = the index v was copied to in that bucket. The pair key keeps a
    // shared source vertex shared inside each output mesh.
    let mut local: Vec<BTreeMap<usize, u32>> = vec![BTreeMap::new(); bucket_count];
    let mut out_vertices: Vec<Vec<Vertex>> = vec![Vec::new(); bucket_count];
    let mut out_indices: Vec<Vec<u32>> = vec![Vec::new(); bucket_count];

    for (triangle, &bucket) in bucket_of_triangle.iter().enumerate() {
        let corners = source_indices
            .get(triangle * 3..triangle * 3 + 3)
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
    // The remainder bucket is the last one; the rest stay in component order.
    let remainder = built
        .pop()
        .ok_or_else(|| CoreError::Geometry("missing remainder bucket".to_string()))?;
    Ok(SeparatedMeshes {
        remainder,
        components: built,
    })
}

/// Rebuild a mesh from split parts, keeping the source name and its texture when
/// the parts carry UVs.
fn rebuild_mesh_with_metadata(
    source: &Mesh,
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
) -> Result<Mesh, CoreError> {
    let mut mesh = Mesh::new(source.name().map(str::to_owned), vertices, indices)?;
    if let Some(texture) = source.texture() {
        if mesh.has_uvs() {
            mesh.set_texture(texture.clone());
        }
    }
    Ok(mesh)
}

pub(super) fn structural_apply() -> LayerContextApply {
    LayerContextApply {
        scene_changed: true,
        structural_scene_change: true,
        ..LayerContextApply::default()
    }
}

pub(in crate::app) fn clone_layer_with_mesh(source: &SceneMesh, mesh: Mesh) -> SceneMesh {
    let mut cloned = SceneMesh::new(mesh)
        .with_source_layer_id(source.export_source_layer_id())
        .with_import_provenance(source)
        .with_transform(source.transform)
        .with_tint(source.tint)
        .with_opacity(source.opacity)
        .with_wireframe(source.wireframe)
        .with_show_vertex_colors(source.show_vertex_colors)
        .with_show_texture(source.show_texture);
    cloned.visible = source.visible;
    cloned.show_orientation = source.show_orientation;
    cloned
}

/// Build the remainder and extracted meshes for Cut without touching scene state.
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
