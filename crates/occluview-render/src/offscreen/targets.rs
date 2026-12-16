//! Offscreen render target validation, creation, and clear-pass setup.

use wgpu::TextureView;

use crate::error::RenderError;

#[derive(Clone, Copy)]
pub(super) struct RenderTargets<'a> {
    pub(super) color: &'a TextureView,
    pub(super) depth: &'a TextureView,
}

/// Reject empty, oversized or unreadable targets before allocating GPU resources.
pub(super) fn validate_render_extent(
    limits: &wgpu::Limits,
    width: u32,
    height: u32,
) -> Result<(), RenderError> {
    if width == 0 || height == 0 {
        return Err(RenderError::Surface(
            "offscreen render dimensions must be at least 1x1".to_string(),
        ));
    }
    if width > limits.max_texture_dimension_2d || height > limits.max_texture_dimension_2d {
        return Err(RenderError::Surface(format!(
            "offscreen render size {width}x{height} exceeds device texture limit {}",
            limits.max_texture_dimension_2d
        )));
    }
    let padded_row_bytes = u64::from(width)
        .saturating_mul(4)
        .div_ceil(256)
        .saturating_mul(256);
    if padded_row_bytes > u64::from(0xFFFF_FF00_u32) {
        return Err(RenderError::Surface(format!(
            "offscreen render width {width} does not fit a readback row"
        )));
    }
    let readback_bytes = padded_row_bytes.saturating_mul(u64::from(height));
    if readback_bytes > limits.max_buffer_size {
        return Err(RenderError::Surface(format!(
            "offscreen readback needs {readback_bytes} bytes, above device buffer limit {}",
            limits.max_buffer_size
        )));
    }
    Ok(())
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

pub(super) fn begin_clear_color_depth_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    color_view: &'a TextureView,
    depth_view: &'a TextureView,
    background: [f64; 4],
    label: &'static str,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: color_view,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color {
                    r: background[0],
                    g: background[1],
                    b: background[2],
                    a: background[3],
                }),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: depth_view,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(1.0),
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(0),
                store: wgpu::StoreOp::Store,
            }),
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_extent_validation_rejects_empty_oversized_and_unreadable_targets() {
        let limits = wgpu::Limits::downlevel_defaults();
        assert!(validate_render_extent(&limits, 1, 1).is_ok());
        assert!(matches!(
            validate_render_extent(&limits, 0, 1),
            Err(RenderError::Surface(_))
        ));
        assert!(matches!(
            validate_render_extent(&limits, 1, 0),
            Err(RenderError::Surface(_))
        ));
        assert!(matches!(
            validate_render_extent(&limits, limits.max_texture_dimension_2d + 1, 1),
            Err(RenderError::Surface(_))
        ));
        let tiny_budget = wgpu::Limits {
            max_buffer_size: 1024,
            ..wgpu::Limits::downlevel_defaults()
        };
        assert!(validate_render_extent(&tiny_budget, 64, 2).is_ok());
        assert!(matches!(
            validate_render_extent(&tiny_budget, 64, 8),
            Err(RenderError::Surface(_))
        ));
        let huge = wgpu::Limits {
            max_texture_dimension_2d: u32::MAX,
            max_buffer_size: u64::MAX,
            ..wgpu::Limits::downlevel_defaults()
        };
        assert!(matches!(
            validate_render_extent(&huge, u32::MAX, 1),
            Err(RenderError::Surface(_))
        ));
    }
}
