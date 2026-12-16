//! Applies the contact paint stops to one layer's per-mesh uniform.

use occluview_contact::ContactScale;
use occluview_core::SceneMesh;
use occluview_render::GpuMeshUniform;

use super::uniform::scene_mesh_uniform;

/// Index of the alpha stop in the contact ramp table.
const CONTACT_RAMP_ALPHA_INDEX: usize = 3;

/// Per-mesh uniform with the contact stops applied; `field_width` is the field stride in texels.
pub(in crate::app) fn scene_mesh_uniform_with_contact(
    scene_mesh: &SceneMesh,
    contact: Option<&ContactScale>,
    field_width: u32,
) -> GpuMeshUniform {
    let mut uniform = scene_mesh_uniform(scene_mesh);
    if let Some(scale) = contact {
        let table = scale.stop_table();
        uniform.set_contact_paint(
            field_width,
            table.ramp[2],
            table.ramp[CONTACT_RAMP_ALPHA_INDEX],
            &table.stops[..usize::try_from(table.count).unwrap_or(0)],
        );
    }
    uniform
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        clippy::float_cmp,
        reason = "Contact paint tests compare exact uniform floats and assert fixture setup."
    )]

    use glam::Vec3;
    use occluview_contact::{ContactScale, TIGHTNESS};
    use occluview_core::{Mesh, SceneMesh, Vertex};

    /// Contact scale level used by the tests.
    const TEST_CONTACT_SCALE: f64 = 0.22;
    /// Field width in texels used by the tests.
    const TEST_FIELD_WIDTH_TEXELS: u32 = 1024;
    /// Field width in texels as a float for uniform comparisons.
    const TEST_FIELD_WIDTH_F32: f32 = 1024.0;
    /// Non-power-of-two field width in texels used by the tests.
    const TEST_ODD_FIELD_WIDTH_TEXELS: u32 = 37;
    /// Non-power-of-two field width as a float for uniform comparisons.
    const TEST_ODD_FIELD_WIDTH_F32: f32 = 37.0;

    fn triangle_entry() -> SceneMesh {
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
        SceneMesh::new(mesh)
    }

    #[test]
    fn a_reading_does_not_restyle_the_layer_it_measures() {
        let entry = triangle_entry();
        let scale = ContactScale::new(&TIGHTNESS, TEST_CONTACT_SCALE);

        let plain = super::scene_mesh_uniform(&entry);
        assert_eq!(
            plain.contact_map, 0,
            "a layer without a reading paints none"
        );

        let painted =
            super::scene_mesh_uniform_with_contact(&entry, Some(&scale), TEST_FIELD_WIDTH_TEXELS);
        assert_eq!(painted.contact_map, 1);
        assert_eq!(
            painted.measured_map, plain.measured_map,
            "a reading must not change how the layer is shaded"
        );
        assert!(
            painted.tint.map(f32::to_bits) == plain.tint.map(f32::to_bits),
            "the operator's tint survives a reading"
        );
        assert_eq!(
            painted.show_texture, plain.show_texture,
            "the operator's texture toggle survives a reading"
        );
        assert!(
            painted.contact_stop_count > 1,
            "the ramp travels with the uniform, which is what makes the slider free"
        );
        assert!(
            (painted.contact_field_width - TEST_FIELD_WIDTH_F32).abs() < f32::EPSILON,
            "the shader divides by this, so it must be the exact texel count"
        );
    }

    #[test]
    fn the_uniform_carries_the_field_width_it_was_given() {
        let entry = triangle_entry();
        let scale = ContactScale::new(&TIGHTNESS, TEST_CONTACT_SCALE);

        let uniform = super::scene_mesh_uniform_with_contact(
            &entry,
            Some(&scale),
            TEST_ODD_FIELD_WIDTH_TEXELS,
        );
        assert_eq!(
            uniform.contact_field_width, TEST_ODD_FIELD_WIDTH_F32,
            "the row stride the field was packed with must reach the uniform"
        );
    }

    #[test]
    fn a_missing_contact_scale_leaves_the_layer_unpainted() {
        let entry = triangle_entry();
        let plain = super::scene_mesh_uniform(&entry);
        let unpainted =
            super::scene_mesh_uniform_with_contact(&entry, None, TEST_FIELD_WIDTH_TEXELS);
        assert_eq!(
            unpainted.contact_map, 0,
            "no contact scale must leave the layer unpainted"
        );
        assert!(
            unpainted.tint.map(f32::to_bits) == plain.tint.map(f32::to_bits),
            "no contact scale must keep the layer tint"
        );
    }
}
