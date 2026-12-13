use crate::mesh::Mesh;

/// Warm Type IV stone for untextured scans; RGBA in tint space.
pub const DEFAULT_UNTEXTURED_MESH_TINT: [f32; 4] = [0.82, 0.68, 0.42, 1.0];
/// Neutral white for meshes that carry vertex colors; RGBA in tint space.
pub const DEFAULT_COLORED_MESH_TINT: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

pub(super) fn default_mesh_tint(mesh: &Mesh) -> [f32; 4] {
    if mesh.carries_color_data() {
        DEFAULT_COLORED_MESH_TINT
    } else {
        DEFAULT_UNTEXTURED_MESH_TINT
    }
}

/// sRGB to linear, for the default scene background.
pub(super) fn srgb_to_linear(srgb: [f32; 4]) -> [f32; 4] {
    let f = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    [f(srgb[0]), f(srgb[1]), f(srgb[2]), srgb[3]]
}
