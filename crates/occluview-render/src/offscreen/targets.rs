use super::Renderer;
use crate::contact_texture::{inert_field_texture, white_base};
use wgpu::TextureView;

pub(super) struct RenderTargets<'a> {
    pub(super) color: &'a TextureView,
    pub(super) depth: &'a TextureView,
}

/// The offscreen path's group-2 bind group: a 1x1 white base, its sampler, and
/// the inert 1x1 contact-field texel. Same resources as
/// [`crate::texture::GpuTexture::fallback`], without keeping the textures.
/// The layout declares all three bindings, so binding 2 must be present even
/// when `contact_map == 0` and the field is never read.
pub(super) fn make_fallback_texture_bind_group(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &Renderer,
) -> wgpu::BindGroup {
    // The returned textures are not kept: the bind group holds a
    // reference to each view, and a view keeps its texture alive.
    let (_base_texture, tex_view, sampler) = white_base(device, queue);
    let (_field_texture, field_view) = inert_field_texture(device, queue);
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("occluview fallback texture bind group"),
        layout: renderer.texture_layout(),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&tex_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&field_view),
            },
        ],
    })
}

pub(super) fn make_color_target(device: &wgpu::Device, size: u32) -> (wgpu::Texture, TextureView) {
    make_color_target_extent(device, size, size)
}

pub(super) fn make_color_target_extent(
    device: &wgpu::Device,
    width: u32,
    height: u32,
) -> (wgpu::Texture, TextureView) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("occluview offscreen color"),
        size: extent_rect(width, height),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (tex, view)
}

pub(super) fn make_depth_target(
    device: &wgpu::Device,
    size: u32,
    format: wgpu::TextureFormat,
) -> (wgpu::Texture, TextureView) {
    make_depth_target_extent(device, size, size, format)
}

pub(super) fn make_depth_target_extent(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> (wgpu::Texture, TextureView) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("occluview offscreen depth"),
        size: extent_rect(width, height),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (tex, view)
}

pub(super) fn extent(size: u32) -> wgpu::Extent3d {
    extent_rect(size, size)
}

pub(super) fn extent_rect(width: u32, height: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}
