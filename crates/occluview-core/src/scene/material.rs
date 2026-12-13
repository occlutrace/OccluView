use crate::mesh::Mesh;

/// Default tint for untextured dental scans (warm Type IV stone), RGBA,
/// components 0..=1, in the renderer's tint space.
pub const DEFAULT_UNTEXTURED_MESH_TINT: [f32; 4] = [0.82, 0.68, 0.42, 1.0];
/// Neutral tint for meshes that already carry scan color or texture data.
pub const DEFAULT_COLORED_MESH_TINT: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

pub(super) fn default_mesh_tint(mesh: &Mesh) -> [f32; 4] {
    if mesh.carries_color_data() {
        DEFAULT_COLORED_MESH_TINT
    } else {
        DEFAULT_UNTEXTURED_MESH_TINT
    }
}

/// Convert sRGB to linear light with the standard piecewise curve.
/// Used only for the default scene background.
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
