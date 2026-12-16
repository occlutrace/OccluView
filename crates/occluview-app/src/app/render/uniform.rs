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
mod tests {
    #![allow(
        clippy::expect_used,
        clippy::float_cmp,
        reason = "Uniform tests compare exact copied float fields and assert fixture setup."
    )]

    use std::sync::Arc;

    use glam::Vec3;
    use occluview_core::{Mesh, Vertex};

    use super::*;

    /// Opaque alpha value of vertex colors.
    const OPAQUE_ALPHA: u8 = 255;
    /// Number of vertex colors in the overlay fixture.
    const OVERLAY_COLOR_COUNT: usize = 3;

    #[test]
    fn a_deviation_overlay_forces_unlit_vertex_colors() {
        let mesh = Mesh::new(
            None,
            vec![
                Vertex::at(Vec3::ZERO),
                Vertex::at(Vec3::new(1.0, 0.0, 0.0)),
                Vertex::at(Vec3::new(0.0, 1.0, 0.0)),
            ],
            vec![0, 1, 2],
        )
        .expect("valid mesh");

        let mut entry = SceneMesh::new(mesh);
        entry.show_vertex_colors = false;
        entry.show_texture = true;

        let plain = scene_mesh_uniform(&entry);
        assert_eq!(plain.measured_map, 0);
        assert_eq!(plain.overlay_paint, 0);
        assert_eq!(plain.show_vertex_colors, 0);

        let colors = Arc::new(vec![[0u8, 0, 0, OPAQUE_ALPHA]; OVERLAY_COLOR_COUNT]);
        let measured = entry
            .clone()
            .with_overlay(OverlayKind::Measured, Some(Arc::clone(&colors)));
        let mapped = scene_mesh_uniform(&measured);
        assert_eq!(mapped.measured_map, 1, "a deviation map must draw unlit");
        assert_eq!(mapped.overlay_paint, 0);
        assert_eq!(mapped.show_vertex_colors, 1);
        assert_eq!(mapped.show_texture, 0);

        let mut textured = entry.clone();
        textured.show_vertex_colors = true;
        let textured = textured.with_overlay(OverlayKind::Measured, Some(Arc::clone(&colors)));
        let textured_mapped = scene_mesh_uniform(&textured);
        assert_eq!(
            textured_mapped.show_texture, 0,
            "a measured map must replace a visible scan texture"
        );

        let paint = entry.with_overlay(OverlayKind::Paint, Some(colors));
        let painted = scene_mesh_uniform(&paint);
        assert_eq!(painted.measured_map, 0, "paint must stay lit");
        assert_eq!(painted.overlay_paint, 1);
        assert_eq!(
            painted.show_vertex_colors, 0,
            "paint respects the scan-colour control"
        );
        assert_eq!(
            painted.show_texture, 0,
            "paint must not reactivate a hidden scan texture"
        );
        assert_eq!(
            painted.tint, plain.tint,
            "paint must not drop the scan's tint"
        );
    }
}
