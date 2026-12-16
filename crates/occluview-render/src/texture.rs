//! Uploads a CPU-side [`MeshTexture`] as a `wgpu` texture with its group-2 bind group.

use occluview_core::MeshTexture;

use crate::contact_texture::inert_field_texture;
use crate::pipeline::Renderer;

/// Box-filter `tex` until both sides fit `limit`; `None` when it already fits,
/// `limit` is 0, or its pixel buffer does not match its dimensions.
fn fit_to_device(tex: &MeshTexture, limit: u32) -> Option<MeshTexture> {
    if limit == 0 || (tex.width <= limit && tex.height <= limit) {
        return None;
    }
    let expected = (tex.width as usize)
        .checked_mul(tex.height as usize)
        .and_then(|pixels| pixels.checked_mul(4));
    if expected != Some(tex.rgba.len()) {
        return None;
    }
    let factor = tex.width.max(tex.height).div_ceil(limit);

    let width = tex.width.div_ceil(factor).max(1);
    let height = tex.height.div_ceil(factor).max(1);
    let width_px = width as usize;
    let height_px = height as usize;
    let source_width = tex.width as usize;
    let source_height = tex.height as usize;
    let factor = factor as usize;
    let mut rgba = Vec::with_capacity(width_px * height_px * 4);
    for y in 0..height_px {
        for x in 0..width_px {
            let mut sums = [0u64; 4];
            let mut counted = 0u64;
            let y_start = y.saturating_mul(factor);
            let y_end = (y + 1).saturating_mul(factor).min(source_height);
            for source_y in y_start..y_end {
                let x_start = x.saturating_mul(factor);
                let x_end = (x + 1).saturating_mul(factor).min(source_width);
                for source_x in x_start..x_end {
                    let at = (source_y * source_width + source_x) * 4;
                    let Some(pixel) = tex.rgba.get(at..at + 4) else {
                        continue;
                    };
                    for (sum, channel) in sums.iter_mut().zip(pixel) {
                        *sum += u64::from(*channel);
                    }
                    counted += 1;
                }
            }
            let counted = counted.max(1);
            for sum in sums {
                rgba.push((sum / counted) as u8);
            }
        }
    }
    tracing::warn!(
        from = format!("{}x{}", tex.width, tex.height),
        to = format!("{width}x{height}"),
        limit,
        "texture larger than the device allows; boxed down to fit"
    );
    Some(MeshTexture::new(width, height, rgba))
}

pub(crate) fn texture_bind_group(
    renderer: &Renderer,
    label: &'static str,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    field_view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    renderer
        .device()
        .create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: renderer.texture_bind_group_layout(),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(field_view),
                },
            ],
        })
}

/// Linear magnification and minification, nearest mipmap, clamp-to-edge on all axes.
fn linear_clamp_sampler(device: &wgpu::Device, label: &'static str) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some(label),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Nearest,
        ..Default::default()
    })
}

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
    let sampler = linear_clamp_sampler(device, "occluview contact sampler");
    (texture, view, sampler)
}

/// A texture resident on the GPU with its view, sampler and group-2 bind group.
pub struct GpuTexture {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    sampler: wgpu::Sampler,
    _contact_field: wgpu::Texture,
    _contact_field_view: wgpu::TextureView,
    /// Group-2 bindings: base color texture, sampler, and contact-field sentinel.
    pub bind_group: wgpu::BindGroup,
}

struct BaseTexture {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    sampler: wgpu::Sampler,
}

impl GpuTexture {
    fn with_base_texture(
        renderer: &Renderer,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bind_group_label: &'static str,
        base: BaseTexture,
    ) -> Self {
        let BaseTexture {
            texture,
            view,
            sampler,
        } = base;
        let (contact_field, contact_field_view) = inert_field_texture(device, queue);
        let bind_group = texture_bind_group(
            renderer,
            bind_group_label,
            &view,
            &sampler,
            &contact_field_view,
        );
        Self {
            _texture: texture,
            view,
            sampler,
            _contact_field: contact_field,
            _contact_field_view: contact_field_view,
            bind_group,
        }
    }

    pub(crate) fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    pub(crate) fn sampler(&self) -> &wgpu::Sampler {
        &self.sampler
    }

    /// 1x1 white fallback material; the mesh shader requires group-2 bindings.
    #[must_use]
    pub fn fallback(renderer: &Renderer, device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let (texture, view, sampler) = white_base(device, queue);
        Self::with_base_texture(
            renderer,
            device,
            queue,
            "occluview fallback texture bind group",
            BaseTexture {
                texture,
                view,
                sampler,
            },
        )
    }

    /// Upload `tex`, boxing it to the device limit; a zero-sized texture or
    /// mismatched pixel buffer yields the fallback.
    #[must_use]
    pub fn upload(
        renderer: &Renderer,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        tex: &MeshTexture,
    ) -> Self {
        if tex.width == 0 || tex.height == 0 {
            return Self::fallback(renderer, device, queue);
        }
        let expected = (tex.width as usize)
            .checked_mul(tex.height as usize)
            .and_then(|pixels| pixels.checked_mul(4));
        if expected != Some(tex.rgba.len()) {
            return Self::fallback(renderer, device, queue);
        }
        let fitted = fit_to_device(tex, device.limits().max_texture_dimension_2d);
        let tex = fitted.as_ref().unwrap_or(tex);

        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("occluview mesh texture"),
            size: wgpu::Extent3d {
                width: tex.width,
                height: tex.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // `Rgba8Unorm`, not sRGB: texel bytes are sampled as stored.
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
            &tex.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(tex.width * 4),
                rows_per_image: Some(tex.height),
            },
            wgpu::Extent3d {
                width: tex.width,
                height: tex.height,
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = linear_clamp_sampler(device, "occluview mesh sampler");
        Self::with_base_texture(
            renderer,
            device,
            queue,
            "occluview mesh texture bind group",
            BaseTexture {
                texture,
                view,
                sampler,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        reason = "texture tests assert box-filter output and fallback behavior"
    )]

    #[test]
    fn an_oversized_texture_is_boxed_down_to_the_device_limit() {
        let mut rgba = Vec::new();
        for _ in 0..2 {
            for x in 0..4 {
                let value = if x < 2 { 40 } else { 200 };
                rgba.extend_from_slice(&[value, value, value, 255]);
            }
        }
        let texture = occluview_core::MeshTexture::new(4, 2, rgba);

        let fitted = super::fit_to_device(&texture, 2).expect("4 px is over a 2 px limit");
        assert_eq!((fitted.width, fitted.height), (2, 1));
        assert_eq!(fitted.rgba, vec![40, 40, 40, 255, 200, 200, 200, 255]);

        assert!(
            super::fit_to_device(&texture, 4).is_none(),
            "a texture that already fits is left alone"
        );
        assert!(
            super::fit_to_device(&texture, 8).is_none(),
            "and so is one well inside the limit"
        );
        assert!(
            super::fit_to_device(&texture, 0).is_none(),
            "a zero limit disables boxing"
        );
    }

    #[test]
    fn boxing_down_fits_both_sides() {
        let texture = occluview_core::MeshTexture::new(9, 5, vec![128; 9 * 5 * 4]);
        let fitted = super::fit_to_device(&texture, 3).expect("9 px is over a 3 px limit");
        assert_eq!((fitted.width, fitted.height), (3, 2));
        assert_eq!(fitted.rgba, vec![128; 3 * 2 * 4]);
    }

    #[test]
    fn boxing_down_averages_each_source_block() {
        let texture = occluview_core::MeshTexture::new(
            2,
            2,
            vec![
                0, 0, 0, 255, 100, 100, 100, 255, 200, 200, 200, 255, 255, 255, 255, 255,
            ],
        );
        let fitted = super::fit_to_device(&texture, 1).expect("2 px is over a 1 px limit");
        assert_eq!((fitted.width, fitted.height), (1, 1));
        assert_eq!(fitted.rgba, vec![138, 138, 138, 255]);
    }

    #[test]
    fn boxing_down_averages_a_partial_edge_block_by_its_texel_count() {
        let texture = occluview_core::MeshTexture::new(
            3,
            2,
            vec![
                0, 0, 0, 255, 0, 0, 0, 255, 200, 200, 200, 255, 0, 0, 0, 255, 0, 0, 0, 255, 200,
                200, 200, 255,
            ],
        );
        let fitted = super::fit_to_device(&texture, 2).expect("3 px is over a 2 px limit");
        assert_eq!((fitted.width, fitted.height), (2, 1));
        assert_eq!(fitted.rgba, vec![0, 0, 0, 255, 200, 200, 200, 255]);
    }

    #[test]
    fn an_oversized_texture_with_a_mismatched_buffer_is_not_boxed() {
        let texture = occluview_core::MeshTexture {
            width: u32::MAX,
            height: u32::MAX,
            rgba: Vec::new(),
        };
        assert!(super::fit_to_device(&texture, 2).is_none());
    }

    #[test]
    fn a_zero_sized_mesh_texture_uploads_the_fallback_without_a_gpu_error() {
        let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
        let renderer = pollster::block_on(crate::Renderer::new_headless(
            wgpu::TextureFormat::Rgba8Unorm,
        ))
        .expect("a headless renderer");
        let texture = occluview_core::MeshTexture::new(0, 0, Vec::new());
        let gpu =
            super::GpuTexture::upload(&renderer, renderer.device(), renderer.queue(), &texture);
        assert_eq!(
            renderer.take_gpu_error(),
            None,
            "a zero-sized texture must not create a zero-sized GPU texture"
        );
        drop(gpu);
    }

    #[test]
    fn an_upload_with_a_mismatched_pixel_buffer_uses_the_fallback() {
        let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
        let renderer = pollster::block_on(crate::Renderer::new_headless(
            wgpu::TextureFormat::Rgba8Unorm,
        ))
        .expect("a headless renderer");
        let texture = occluview_core::MeshTexture {
            width: 4,
            height: 4,
            rgba: Vec::new(),
        };
        let gpu =
            super::GpuTexture::upload(&renderer, renderer.device(), renderer.queue(), &texture);
        assert_eq!(
            renderer.take_gpu_error(),
            None,
            "a mismatched texture buffer must take the fallback without a GPU error"
        );
        drop(gpu);
    }
}
