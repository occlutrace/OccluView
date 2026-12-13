//! Group-2 material for a layer that paints an occlusal contact field.
//!
//! The field is one signed distance per vertex, in millimetres (positive gap,
//! zero touch, negative penetration), packed as one f32 bit pattern per
//! `Rgba8Unorm` texel and read by vertex index. A layer without contacts binds
//! an inert 1x1 field so the three-binding layout stays complete. The colour
//! ramp lives in `GpuMeshUniform`.

use crate::pipeline::Renderer;
use crate::texture::GpuTexture;

/// Bytes per texel of the packed field texture (`Rgba8Unorm`).
const FIELD_TEXEL_BYTES: usize = 4;

/// Distance packed for a vertex with no opposing surface, in millimetres.
/// Replaces the kernel's `+inf` and sits past every law's paint edge.
pub const FIELD_FAR_SENTINEL_MM: f32 = 0.5;

/// A packed signed contact field ready to upload: four bytes per `f32` texel.
#[derive(Clone, Debug, PartialEq)]
pub struct ContactFieldTexels {
    /// `width * height * 4` bytes, row-major, one little-endian `f32` per texel.
    pub rgba: Vec<u8>,
    /// Row stride in texels; the shader addresses `(index % width, index / width)`.
    pub width: u32,
    /// Texel rows; `width * height` may exceed the vertex count (padding).
    pub height: u32,
}

impl ContactFieldTexels {
    /// Build a field from packed bytes. `None` unless both dimensions are
    /// non-zero and `rgba` is exactly `width * height * 4` bytes.
    #[must_use]
    pub fn new(rgba: Vec<u8>, width: u32, height: u32) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }
        let expected = usize::try_from(width).ok()? * usize::try_from(height).ok()?;
        let expected = expected.checked_mul(FIELD_TEXEL_BYTES)?;
        if rgba.len() != expected {
            return None;
        }
        Some(Self {
            rgba,
            width,
            height,
        })
    }

    /// Pack one millimetre value per vertex into rows at most `max_width` wide.
    /// Pads a partial last row and stores non-finite values as the sentinel.
    #[must_use]
    pub fn from_values(values: &[f32], max_width: u32) -> Option<Self> {
        if values.is_empty() || max_width == 0 {
            return None;
        }
        let width = max_width.min(u32::try_from(values.len()).ok()?);
        let height = u32::try_from(values.len()).ok()?.div_ceil(width);
        let texels = usize::try_from(width).ok()? * usize::try_from(height).ok()?;
        let mut rgba = Vec::with_capacity(texels * FIELD_TEXEL_BYTES);
        for index in 0..texels {
            let value = values.get(index).copied().unwrap_or(FIELD_FAR_SENTINEL_MM);
            let value = if value.is_finite() {
                value
            } else {
                FIELD_FAR_SENTINEL_MM
            };
            rgba.extend_from_slice(&value.to_le_bytes());
        }
        Self::new(rgba, width, height)
    }

    /// The 1x1 sentinel field bound when a layer has no field.
    #[must_use]
    pub fn inert() -> Self {
        Self {
            rgba: FIELD_FAR_SENTINEL_MM.to_le_bytes().to_vec(),
            width: 1,
            height: 1,
        }
    }
}

/// Group-2 material for a layer that paints a contact field: base texture (or a
/// white 1x1 fallback), sampler, and the packed field.
pub struct GpuContactMaterial {
    /// The 1x1 white base built here when the layer has no texture.
    #[allow(dead_code)]
    base_owned: Option<WhiteBase>,
    #[allow(dead_code)]
    field_texture: wgpu::Texture,
    #[allow(dead_code)]
    field_view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
}

/// A 1×1 white base texture with the view and sampler a bind group needs.
struct WhiteBase {
    #[allow(dead_code)]
    texture: wgpu::Texture,
    #[allow(dead_code)]
    view: wgpu::TextureView,
    #[allow(dead_code)]
    sampler: wgpu::Sampler,
}

impl GpuContactMaterial {
    /// Upload one packed field and build the group-2 bind group. `field.rgba` is
    /// copied verbatim; `base` is the layer's own texture, bound unchanged.
    #[must_use]
    pub fn upload(
        renderer: &Renderer,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        field: &ContactFieldTexels,
        base: Option<&GpuTexture>,
    ) -> Self {
        if let Some(texture) = base {
            let (field_texture, field_view, bind_group) = build_bind_group(
                renderer,
                device,
                queue,
                field,
                texture.view(),
                texture.sampler(),
            );
            return Self {
                base_owned: None,
                field_texture,
                field_view,
                bind_group,
            };
        }
        // An untextured layer still needs a complete group; the white 1x1 keeps
        // the shader's `has_texture == 0` branch in charge.
        let (texture, view, sampler) = white_base(device, queue);
        let (field_texture, field_view, bind_group) =
            build_bind_group(renderer, device, queue, field, &view, &sampler);
        Self {
            base_owned: Some(WhiteBase {
                texture,
                view,
                sampler,
            }),
            field_texture,
            field_view,
            bind_group,
        }
    }

    /// The group-2 bind group to bind for this layer.
    pub(crate) fn bind_group(&self) -> &wgpu::BindGroup {
        &self.bind_group
    }
}

/// Builds the group-2 bind group: base texture, sampler, packed field.
#[allow(clippy::too_many_arguments)]
fn build_bind_group(
    renderer: &Renderer,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    field: &ContactFieldTexels,
    base_view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> (wgpu::Texture, wgpu::TextureView, wgpu::BindGroup) {
    let (field_texture, field_view) = upload_field_texture(device, queue, field);
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("occluview contact field bind group"),
        layout: renderer.texture_layout(),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(base_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&field_view),
            },
        ],
    });
    (field_texture, field_view, bind_group)
}

/// The shared 1x1 white base texture and sampler for a layer with no atlas.
pub(crate) fn white_base(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> (wgpu::Texture, wgpu::TextureView, wgpu::Sampler) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("occluview white base texture"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &[255, 255, 255, 255],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("occluview contact sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Nearest,
        ..Default::default()
    });
    (texture, view, sampler)
}

/// The 1x1 sentinel field bound when a layer has no contact field.
pub(crate) fn inert_field_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> (wgpu::Texture, wgpu::TextureView) {
    upload_field_texture(device, queue, &ContactFieldTexels::inert())
}

/// Upload `field` as an `Rgba8Unorm` texture, one texel per four bytes.
fn upload_field_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    field: &ContactFieldTexels,
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("occluview contact field texture"),
        size: wgpu::Extent3d {
            width: field.width,
            height: field.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // Not sRGB: the texels are `f32` bytes, and the format must stay filterable
        // because group 2 holds a filtering sampler.
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &field.rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(field.width * FIELD_TEXEL_BYTES as u32),
            rows_per_image: Some(field.height),
        },
        wgpu::Extent3d {
            width: field.width,
            height: field.height,
            depth_or_array_layers: 1,
        },
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::float_cmp)]

    use super::*;

    #[test]
    fn a_packed_value_survives_the_byte_pattern_round_trip() {
        let values = [
            -0.22_f32,
            0.0,
            0.015,
            FIELD_FAR_SENTINEL_MM,
            f32::MIN,
            f32::MAX,
        ];
        let field = ContactFieldTexels::from_values(&values, 16).expect("a packed field");

        assert_eq!((field.width, field.height), (6, 1));
        for (index, expected) in values.iter().enumerate() {
            let at = index * 4;
            let bytes = &field.rgba[at..at + 4];
            let decoded = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            assert_eq!(
                decoded.to_bits(),
                expected.to_bits(),
                "texel {index} must decode to the exact value it was packed from"
            );
        }
    }

    #[test]
    fn a_ragged_last_row_is_padded_with_the_sentinel() {
        let field = ContactFieldTexels::from_values(&[-0.1, -0.2, -0.3, -0.4, -0.5], 4)
            .expect("a packed field");

        assert_eq!((field.width, field.height), (4, 2));
        assert_eq!(field.rgba.len(), 8 * 4);
        for index in 5..8 {
            let at = index * 4;
            let decoded = f32::from_le_bytes([
                field.rgba[at],
                field.rgba[at + 1],
                field.rgba[at + 2],
                field.rgba[at + 3],
            ]);
            assert_eq!(decoded, FIELD_FAR_SENTINEL_MM, "texel {index} is padding");
        }
    }

    #[test]
    fn a_non_finite_field_value_is_packed_as_the_far_sentinel() {
        let field = ContactFieldTexels::from_values(&[f32::INFINITY, f32::NAN, 0.02], 3)
            .expect("a packed field");

        for index in [0usize, 1] {
            let at = index * 4;
            let decoded = f32::from_le_bytes([
                field.rgba[at],
                field.rgba[at + 1],
                field.rgba[at + 2],
                field.rgba[at + 3],
            ]);
            assert_eq!(decoded, FIELD_FAR_SENTINEL_MM);
        }
    }

    #[test]
    fn a_field_that_does_not_match_its_dimensions_is_refused() {
        assert!(ContactFieldTexels::new(vec![0; 7], 2, 1).is_none());
        assert!(ContactFieldTexels::new(vec![0; 8], 2, 1).is_some());
        assert!(ContactFieldTexels::new(Vec::new(), 0, 1).is_none());
        assert!(ContactFieldTexels::from_values(&[], 4).is_none());
    }

    /// Wider than any law's paint edge.
    const WIDEST_LAW_PAINT_FAR_MM: f32 = 0.2;
    const _: () = assert!(FIELD_FAR_SENTINEL_MM > WIDEST_LAW_PAINT_FAR_MM);

    #[test]
    fn the_sentinel_survives_its_own_byte_pattern() {
        assert_eq!(
            f32::from_le_bytes(FIELD_FAR_SENTINEL_MM.to_le_bytes()),
            FIELD_FAR_SENTINEL_MM
        );
    }
}
