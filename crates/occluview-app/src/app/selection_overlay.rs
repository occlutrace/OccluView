//! Selection overlay construction: per-layer selection meshes and overlay scene data.

use glam::Mat4;
use occluview_core::{Mesh, Scene, SceneMeshId, Vertex};
use occluview_mesh_edit::FaceSelection;
use occluview_render::{GpuMeshUniform, PreparedSceneSource};

use crate::edit_mode::EditModeController;

const SELECTION_OVERLAY_TINT: [f32; 4] = [1.0, 1.0, 0.0, 1.0];

/// Opacity of the selected-face overlay fill.
const SELECTION_OVERLAY_OPACITY: f32 = 0.34;

const SELECTION_OVERLAY_VERTEX_COLOR: [u8; 4] = [255, 255, 0, 255];

/// Number of vertex indices per triangle.
const VERTICES_PER_TRIANGLE: usize = 3;

struct SelectionOverlaySource {
    mesh: Mesh,
    uniform: GpuMeshUniform,
}

impl SelectionOverlaySource {
    fn source(&self) -> PreparedSceneSource<'_> {
        PreparedSceneSource {
            mesh: &self.mesh,
            uniform: self.uniform,
            visible: true,
            wireframe: false,
            // Display-only selection highlight; no contact map is attached.
            contact: None,
        }
    }
}

/// CPU-owned overlay scene that uploads as one renderer scene.
pub(super) struct SelectionOverlayScene {
    layers: Vec<SelectionOverlaySource>,
}

impl SelectionOverlayScene {
    /// Prepared sources for each selected layer in the overlay.
    pub(super) fn prepared_sources(&self) -> Vec<PreparedSceneSource<'_>> {
        self.layers
            .iter()
            .map(SelectionOverlaySource::source)
            .collect()
    }
}

/// Translucent fill overlay for the visible face selection in `scene`; `None`
/// when no layer has a drawable selection.
pub(super) fn selection_overlay_for_scene(
    scene: &Scene,
    edit_mode: &EditModeController,
) -> Option<SelectionOverlayScene> {
    let selections = edit_mode
        .visible_selection_plan(scene)
        .into_iter()
        .map(|entry| (entry.layer_id, entry.selection));
    overlay_scene_for_selections(scene, selections)
}

/// Build one overlay from `(layer, selection)` pairs, dropping hidden layers
/// and selections whose triangle count does not match the mesh.
fn overlay_scene_for_selections<I>(scene: &Scene, selections: I) -> Option<SelectionOverlayScene>
where
    I: IntoIterator<Item = (SceneMeshId, FaceSelection)>,
{
    let layers = selections
        .into_iter()
        .filter_map(|(layer_id, selection)| {
            selection_overlay_for_layer(scene, layer_id, &selection)
        })
        .collect::<Vec<_>>();
    (!layers.is_empty()).then_some(SelectionOverlayScene { layers })
}

/// `None` for no selection, a missing or hidden layer, a point cloud, or a stale selection.
fn selection_overlay_for_layer(
    scene: &Scene,
    layer_id: SceneMeshId,
    selection: &FaceSelection,
) -> Option<SelectionOverlaySource> {
    if selection.selected_count() == 0 {
        return None;
    }

    let entry = scene.meshes().iter().find(|entry| entry.id() == layer_id)?;
    if !entry.visible || entry.mesh.is_point_cloud() {
        return None;
    }
    if selection.len() != entry.mesh.triangle_count() {
        return None;
    }

    let mut vertices = Vec::with_capacity(selection.selected_count() * VERTICES_PER_TRIANGLE);
    let mut indices = Vec::with_capacity(selection.selected_count() * VERTICES_PER_TRIANGLE);
    for (triangle_index, triangle) in entry
        .mesh
        .indices()
        .as_chunks::<VERTICES_PER_TRIANGLE>()
        .0
        .iter()
        .enumerate()
    {
        if !selection.as_slice()[triangle_index] {
            continue;
        }
        for raw_index in triangle {
            let vertex_index = usize::try_from(*raw_index).ok()?;
            let vertex = *entry.mesh.vertices().get(vertex_index)?;
            vertices.push(selection_overlay_vertex(vertex));
            indices.push(u32::try_from(indices.len()).ok()?);
        }
    }
    if indices.is_empty() {
        return None;
    }

    let mesh = Mesh::new(Some("selection overlay".to_string()), vertices, indices).ok()?;
    Some(SelectionOverlaySource {
        mesh,
        uniform: GpuMeshUniform {
            model: Mat4::from(entry.transform).to_cols_array(),
            tint: SELECTION_OVERLAY_TINT,
            opacity: SELECTION_OVERLAY_OPACITY,
            has_texture: 0,
            show_orientation: 0,
            show_vertex_colors: 1,
            show_texture: 1,
            measured_map: 0,
            ..GpuMeshUniform::identity()
        },
    })
}

fn selection_overlay_vertex(vertex: Vertex) -> Vertex {
    vertex.with_color(SELECTION_OVERLAY_VERTEX_COLOR)
}

#[cfg(test)]
mod tests;
