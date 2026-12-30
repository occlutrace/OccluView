//! Bakes per-vertex RGBA by bilinear atlas sampling when color and texture output are enabled.
//! Returns None unless the mesh is a nonempty triangle mesh with UVs and a valid attached atlas.

use occluview_core::{Mesh, MeshKind, MeshTexture};

use super::{MeshWriteOptions, Rgba8};

/// One RGBA per vertex in mesh order, bilinear from the attached atlas; `None` unless the options
/// request vertex colors and texture sampling, the mesh is a triangle mesh with UVs and at least
/// one face, and the attached texture has nonzero width and height with
/// `rgba.len() == width * height * 4`.
pub(super) fn baked_colors(mesh: &Mesh, options: &MeshWriteOptions) -> Option<Vec<Rgba8>> {
    let texture = bakeable_texture(mesh, options)?;
    Some(
        mesh.vertices()
            .iter()
            .map(|vertex| sample_bilinear(texture, vertex.uv))
            .collect(),
    )
}

/// The atlas [`baked_colors`] samples; when it is `Some`, writers emit no UVs.
pub(super) fn bakeable_texture<'a>(
    mesh: &'a Mesh,
    options: &MeshWriteOptions,
) -> Option<&'a MeshTexture> {
    if !options.include_vertex_colors() || !options.include_texture() {
        return None;
    }
    let texture = mesh.texture()?;
    if mesh.kind() != MeshKind::TriangleMesh || !mesh.has_uvs() || mesh.indices().is_empty() {
        return None;
    }
    let expected_length = (texture.width() as usize)
        .checked_mul(texture.height() as usize)
        .and_then(|pixels| pixels.checked_mul(4));
    if texture.width() == 0
        || texture.height() == 0
        || expected_length != Some(texture.rgba().len())
    {
        return None;
    }
    Some(texture)
}

/// Bilinear sample at `uv` in the mesh's top-left UV frame with clamp-to-edge and no sRGB decode;
/// a non-finite `uv` or zero width or height returns white. `texture.rgba()` must be
/// `width * height * 4` bytes.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "indices are clamped to the texture bounds and samples are rounded to 0..=255"
)]
fn sample_bilinear(texture: &MeshTexture, uv: [f32; 2]) -> Rgba8 {
    if !uv[0].is_finite() || !uv[1].is_finite() {
        return [255, 255, 255, 255];
    }
    let width = texture.width() as usize;
    let height = texture.height() as usize;
    if width == 0 || height == 0 {
        return [255, 255, 255, 255];
    }
    let x = f64::from(uv[0]) * width as f64 - 0.5;
    let y = f64::from(uv[1]) * height as f64 - 0.5;
    let floor_x = x.floor();
    let floor_y = y.floor();
    let fx = x - floor_x;
    let fy = y - floor_y;
    let clamp_index =
        |value: f64, max: usize| -> usize { value.clamp(0.0, (max - 1) as f64) as usize };
    let x0 = clamp_index(floor_x, width);
    let x1 = clamp_index(floor_x + 1.0, width);
    let y0 = clamp_index(floor_y, height);
    let y1 = clamp_index(floor_y + 1.0, height);
    let texel = |ix: usize, iy: usize| -> [f64; 4] {
        let offset = (iy * width + ix) * 4;
        let pixel = &texture.rgba()[offset..offset + 4];
        [
            f64::from(pixel[0]),
            f64::from(pixel[1]),
            f64::from(pixel[2]),
            f64::from(pixel[3]),
        ]
    };
    let top_left = texel(x0, y0);
    let top_right = texel(x1, y0);
    let bottom_left = texel(x0, y1);
    let bottom_right = texel(x1, y1);
    let mut out: Rgba8 = [0_u8; 4];
    for (channel, value) in out.iter_mut().enumerate() {
        let top = top_left[channel] * (1.0 - fx) + top_right[channel] * fx;
        let bottom = bottom_left[channel] * (1.0 - fx) + bottom_right[channel] * fx;
        *value = (top * (1.0 - fy) + bottom * fy).round().clamp(0.0, 255.0) as u8;
    }
    out
}

#[cfg(test)]
mod tests;
