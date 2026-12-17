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
mod tests;
