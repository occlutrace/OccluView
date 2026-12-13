//! Per-mesh uniforms for one scene layer.

use super::super::{GpuMeshUniform, Mat4, SceneMesh};

pub(super) fn scene_mesh_uniform(entry: &SceneMesh) -> GpuMeshUniform {
    // `overlay_kind` is the single source of truth for these flags.
    let measured = entry.overlay_kind() == Some(occluview_core::OverlayKind::Measured);
    let paint = entry.overlay_kind() == Some(occluview_core::OverlayKind::Paint);
    GpuMeshUniform {
        model: Mat4::from(entry.transform).to_cols_array(),
        tint: entry.tint,
        opacity: entry.opacity,
        has_texture: u32::from(entry.mesh.texture().is_some()),
        show_orientation: u32::from(entry.show_orientation),
        show_vertex_colors: u32::from(entry.show_vertex_colors || measured),
        // A measured map replaces the texture; paint draws over it.
        show_texture: u32::from(entry.show_texture && entry.show_vertex_colors && !measured),
        measured_map: u32::from(measured),
        overlay_paint: u32::from(paint),
        ..GpuMeshUniform::identity()
    }
}
