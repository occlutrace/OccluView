//! Group-2 resources for an occlusal contact field.

use crate::pipeline::Renderer;
use crate::texture::{GpuTexture, texture_bind_group, white_base};

const FIELD_TEXEL_BYTES: usize = 4;

/// Sentinel for an unmeasured vertex or unused texel, in millimeters; past every paint gate.
pub const FIELD_FAR_SENTINEL_MM: f32 = 0.5;

/// Signed contact measurements, one little-endian `f32` per texel, in millimeters.
#[derive(Clone, Debug, PartialEq)]
pub struct ContactFieldTexels {
    /// Packed row-major `f32` bytes, `width * height * 4` long.
    pub rgba: Vec<u8>,
    /// Width in texels.
    pub width: u32,
    /// Height in texels.
    pub height: u32,
}

impl ContactFieldTexels {
    /// Build from packed bytes; `None` unless dimensions are non-zero and the length matches.
    #[must_use]
    pub fn new(rgba: Vec<u8>, width: u32, height: u32) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }
        let width_usize = usize::try_from(width).ok()?;
        let height_usize = usize::try_from(height).ok()?;
        let expected = width_usize.checked_mul(height_usize)?;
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

    /// Pack one value per vertex into rows at most `max_width` wide; non-finite
    /// values and unused cells become the sentinel.
    /// `None` for empty `values`, zero `max_width`, or a packed size that does not fit `usize`.
    #[must_use]
    pub fn from_values(values: &[f32], max_width: u32) -> Option<Self> {
        if values.is_empty() || max_width == 0 {
            return None;
        }
        let width = max_width.min(u32::try_from(values.len()).ok()?);
        let height = u32::try_from(values.len()).ok()?.div_ceil(width);
        let texels = usize::try_from(width)
            .ok()?
            .checked_mul(usize::try_from(height).ok()?)?;
        let byte_count = texels.checked_mul(FIELD_TEXEL_BYTES)?;
        let mut rgba = Vec::with_capacity(byte_count);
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

    #[must_use]
    fn inert() -> Self {
        Self {
            rgba: FIELD_FAR_SENTINEL_MM.to_le_bytes().to_vec(),
            width: 1,
            height: 1,
        }
    }
}

pub(crate) struct GpuContactMaterial {
    _base_owned: Option<WhiteBase>,
    _field_texture: wgpu::Texture,
    _field_view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
}

struct WhiteBase {
    _texture: wgpu::Texture,
    _view: wgpu::TextureView,
    _sampler: wgpu::Sampler,
}

impl GpuContactMaterial {
    #[must_use]
    pub(crate) fn upload(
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
                BaseView {
                    view: texture.view(),
                    sampler: texture.sampler(),
                },
            );
            return Self {
                _base_owned: None,
                _field_texture: field_texture,
                _field_view: field_view,
                bind_group,
            };
        }
        let (texture, view, sampler) = white_base(device, queue);
        let (field_texture, field_view, bind_group) = build_bind_group(
            renderer,
            device,
            queue,
            field,
            BaseView {
                view: &view,
                sampler: &sampler,
            },
        );
        Self {
            _base_owned: Some(WhiteBase {
                _texture: texture,
                _view: view,
                _sampler: sampler,
            }),
            _field_texture: field_texture,
            _field_view: field_view,
            bind_group,
        }
    }

    pub(crate) fn bind_group(&self) -> &wgpu::BindGroup {
        &self.bind_group
    }
}

struct BaseView<'a> {
    view: &'a wgpu::TextureView,
    sampler: &'a wgpu::Sampler,
}

fn build_bind_group(
    renderer: &Renderer,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    field: &ContactFieldTexels,
    base: BaseView<'_>,
) -> (wgpu::Texture, wgpu::TextureView, wgpu::BindGroup) {
    let (field_texture, field_view) = upload_field_texture(device, queue, field);
    let bind_group = texture_bind_group(
        renderer,
        "occluview contact field bind group",
        base.view,
        base.sampler,
        &field_view,
    );
    (field_texture, field_view, bind_group)
}

pub(crate) fn inert_field_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> (wgpu::Texture, wgpu::TextureView) {
    upload_field_texture(device, queue, &ContactFieldTexels::inert())
}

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
mod tests;
