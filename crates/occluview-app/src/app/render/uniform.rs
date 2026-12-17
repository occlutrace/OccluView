//! Per-mesh uniforms for one scene layer.

use glam::Mat4;
use occluview_core::{OverlayKind, SceneMesh};
use occluview_render::GpuMeshUniform;

/// A measured overlay selects the deviation map, forces vertex colors on and
/// hides the scan texture; a paint overlay mixes the layer's vertex colors over
/// the base color by alpha, with the visibility flags of a plain layer.
pub(super) fn scene_mesh_uniform(entry: &SceneMesh) -> GpuMeshUniform {
    let overlay = entry.overlay_kind();
    let measured = overlay == Some(OverlayKind::Measured);
    let paint = overlay == Some(OverlayKind::Paint);
    GpuMeshUniform {
        model: Mat4::from(entry.transform).to_cols_array(),
        tint: entry.tint,
        opacity: entry.opacity,
        has_texture: u32::from(entry.mesh.texture().is_some()),
        show_orientation: u32::from(entry.show_orientation),
        show_vertex_colors: u32::from(entry.show_vertex_colors || measured),
        show_texture: u32::from(entry.show_texture && entry.show_vertex_colors && !measured),
        measured_map: u32::from(measured),
        overlay_paint: u32::from(paint),
        ..GpuMeshUniform::identity()
    }
}

#[cfg(test)]
mod tests;
