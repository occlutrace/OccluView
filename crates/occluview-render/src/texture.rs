//! GPU texture upload: decodes a CPU-side [`MeshTexture`] into a `wgpu::Texture`
//! + view + sampler + bind group, ready to bind at group 2.

use crate::contact_texture::{inert_field_texture, white_base};
use crate::pipeline::Renderer;
use occluview_core::MeshTexture;

/// Box-filter `tex` by an integer factor until both sides fit `limit`.
///
/// Returns `None` when the texture already fits or `limit` is 0.
fn fit_to_device(tex: &MeshTexture, limit: u32) -> Option<MeshTexture> {
    if limit == 0 || (tex.width <= limit && tex.height <= limit) {
        return None;
    }
    let mut factor = 2u32;
    while tex.width.div_ceil(factor) > limit || tex.height.div_ceil(factor) > limit {
        factor = factor.checked_add(1)?;
    }

    let width = tex.width.div_ceil(factor).max(1);
    let height = tex.height.div_ceil(factor).max(1);
    let mut rgba = Vec::with_capacity((width as usize) * (height as usize) * 4);
    for y in 0..height {
        for x in 0..width {
            let mut sums = [0u32; 4];
            let mut counted = 0u32;
            for source_y in y * factor..((y + 1) * factor).min(tex.height) {
                for source_x in x * factor..((x + 1) * factor).min(tex.width) {
                    let at = ((source_y as usize) * (tex.width as usize) + source_x as usize) * 4;
                    let Some(pixel) = tex.rgba.get(at..at + 4) else {
                        continue;
                    };
                    for (sum, channel) in sums.iter_mut().zip(pixel) {
                        *sum += u32::from(*channel);
                    }
                    counted += 1;
                }
            }
            let counted = counted.max(1);
            for sum in sums {
                #[allow(clippy::cast_possible_truncation)]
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

/// A texture resident on the GPU: the texture, its view, a sampler and the
/// group-2 bind group (binding 0 view, 1 sampler, 2 packed contact field).
/// `view` and `sampler` are readable through [`Self::view`]/[`Self::sampler`].
pub struct GpuTexture {
    #[allow(dead_code)]
    pub(crate) texture: wgpu::Texture,
    #[allow(dead_code)]
    pub(crate) view: wgpu::TextureView,
    #[allow(dead_code)]
    pub(crate) sampler: wgpu::Sampler,
    /// Inert 1x1 contact-field sentinel bound at group-2 binding 2.
    #[allow(dead_code)]
    pub(crate) contact_field: wgpu::Texture,
    #[allow(dead_code)]
    pub(crate) contact_field_view: wgpu::TextureView,
    pub bind_group: wgpu::BindGroup,
}

impl GpuTexture {
    /// The GPU view, so a sibling group-2 material can bind this scan's own
    /// texture alongside its own field.
    pub(crate) fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    /// The sampler that belongs with [`Self::view`].
    pub(crate) fn sampler(&self) -> &wgpu::Sampler {
        &self.sampler
    }

    /// Build the 1x1 white fallback material for a mesh with no texture.
    ///
    /// The mesh shader requires a bound group-2 texture, sampler and field even
    /// when `has_texture == 0`, so this material binds white and the inert
    /// field.
    #[must_use]
    pub fn fallback(renderer: &Renderer, device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let (texture, view, sampler) = white_base(device, queue);
        let (contact_field, contact_field_view) = inert_field_texture(device, queue);
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("occluview fallback texture bind group"),
            layout: renderer.texture_layout(),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&contact_field_view),
                },
            ],
        });
        Self {
            texture,
            view,
            sampler,
            contact_field,
            contact_field_view,
            bind_group,
        }
    }

    /// Upload a CPU-side [`MeshTexture`] and build its group-2 bind group.
    ///
    /// Binds linear filtering with clamp-to-edge on all axes.
    #[must_use]
    pub fn upload(
        renderer: &Renderer,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        tex: &MeshTexture,
    ) -> Self {
        // A texture over the device limit is boxed down, not dropped: readers
        // accept up to 8192 while some devices stop at 2048.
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
            // `Rgba8Unorm`, not `Rgba8UnormSrgb`: the pipeline writes into an
            // `Rgba8Unorm` target and encodes nothing on output, so an sRGB-typed
            // texture would decode to linear and then be written out as if sRGB.
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        // Rows are tightly packed at 4 bytes per pixel.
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
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("occluview mesh sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        // A textured scan paints no contacts, but the group-2 layout has three
        // bindings, so binding 2 carries the inert sentinel.
        let (contact_field, contact_field_view) = inert_field_texture(device, queue);
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("occluview mesh texture bind group"),
            layout: renderer.texture_layout(),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&contact_field_view),
                },
            ],
        });
        Self {
            texture,
            view,
            sampler,
            contact_field,
            contact_field_view,
            bind_group,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    /// A texture over the device limit is boxed down, not dropped.
    #[test]
    fn an_oversized_texture_is_boxed_down_to_the_device_limit() {
        // 4x2 of two solid halves, so the average of each box is exact.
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
    }

    /// The factor is chosen so both sides fit, not just the wider one.
    #[test]
    fn boxing_down_fits_both_sides() {
        let texture = occluview_core::MeshTexture::new(9, 5, vec![128; 9 * 5 * 4]);
        let fitted = super::fit_to_device(&texture, 3).expect("9 px is over a 3 px limit");
        assert!(
            fitted.width <= 3 && fitted.height <= 3,
            "got {}x{}",
            fitted.width,
            fitted.height
        );
        assert_eq!(
            fitted.rgba.len(),
            (fitted.width as usize) * (fitted.height as usize) * 4
        );
    }
}
