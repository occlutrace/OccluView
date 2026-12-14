#[derive(Debug)]
pub(super) struct VisiblePixelStats {
    pub(super) count: usize,
    pub(super) mean_x: f64,
}

/// RGB channel value above which a pixel counts as drawn; the targets clear to black.
const VISIBLE_CHANNEL_MIN: u8 = 12;

/// Count and mean pane-local x of the pixels above [`VISIBLE_CHANNEL_MIN`];
/// the mean is `0.0` when no pixel is visible.
pub(super) fn visible_pixel_stats(
    pixels: &[[u8; 4]],
    image_width: u32,
    pane_width: u32,
    pane_x: u32,
) -> VisiblePixelStats {
    let mut count = 0usize;
    let mut sum_x = 0u64;
    let pane_x = pane_x as usize;
    let pane_width = pane_width as usize;
    for row in pixels.chunks_exact(image_width as usize) {
        for (local_x, pixel) in row.iter().skip(pane_x).take(pane_width).enumerate() {
            if pixel[0] > VISIBLE_CHANNEL_MIN
                || pixel[1] > VISIBLE_CHANNEL_MIN
                || pixel[2] > VISIBLE_CHANNEL_MIN
            {
                count += 1;
                sum_x += local_x as u64;
            }
        }
    }
    VisiblePixelStats {
        count,
        mean_x: if count == 0 {
            0.0
        } else {
            sum_x as f64 / count as f64
        },
    }
}

pub(super) struct PeerIsolationTarget {
    color: wgpu::Texture,
    pub(super) color_view: wgpu::TextureView,
    pub(super) depth_view: wgpu::TextureView,
    readback: wgpu::Buffer,
    width: u32,
    height: u32,
}

impl PeerIsolationTarget {
    pub(super) fn new(renderer: &crate::Renderer, width: u32, height: u32) -> Self {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let color = renderer.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("peer isolation color"),
            size,
            mip_level_count: 1,
            sample_count: renderer.sample_count(),
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let depth = renderer.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("peer isolation depth"),
            size,
            mip_level_count: 1,
            sample_count: renderer.sample_count(),
            dimension: wgpu::TextureDimension::D2,
            format: renderer.depth_format(),
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let color_view = color.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
        let readback = renderer.device().create_buffer(&wgpu::BufferDescriptor {
            label: Some("peer isolation readback"),
            size: u64::from(width) * u64::from(height) * 4,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self {
            color,
            color_view,
            depth_view,
            readback,
            width,
            height,
        }
    }

    pub(super) fn copy_to_buffer(&self, encoder: &mut wgpu::CommandEncoder) {
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.color,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &self.readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.width * 4),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
    }

    #[allow(clippy::expect_used)]
    pub(super) fn read(&self, device: &wgpu::Device) -> Vec<[u8; 4]> {
        use std::sync::mpsc;

        let slice = self.readback.slice(..);
        let (map_tx, map_rx) = mpsc::sync_channel(1);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = map_tx.send(result);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("wait for peer isolation readback");
        map_rx
            .recv()
            .expect("peer isolation readback callback")
            .expect("peer isolation readback maps");
        let mapped = slice
            .get_mapped_range()
            .expect("mapped peer isolation pixels");
        let pixels = bytemuck::cast_slice(&mapped).to_vec();
        drop(mapped);
        self.readback.unmap();
        pixels
    }
}

/// Draw Sculpt's display-only volume into a pass shaped exactly like the live
/// one: this renderer's depth format and sample count.
pub(super) fn draw_sculpt_into_a_live_shaped_pass(renderer: &crate::Renderer) {
    use crate::{GpuCamera, SculptToolShape, SculptToolUniform};
    use glam::Mat4;

    let device = renderer.device();
    let size = wgpu::Extent3d {
        width: 32,
        height: 24,
        depth_or_array_layers: 1,
    };
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("sculpt live compatibility color"),
        size,
        mip_level_count: 1,
        sample_count: renderer.sample_count(),
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let depth = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("sculpt live compatibility depth"),
        size,
        mip_level_count: 1,
        sample_count: renderer.sample_count(),
        dimension: wgpu::TextureDimension::D2,
        format: renderer.depth_format(),
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let color_view = color.create_view(&wgpu::TextureViewDescriptor::default());
    let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());

    renderer.set_camera(&GpuCamera::new(
        Mat4::IDENTITY,
        Mat4::IDENTITY,
        glam::Vec3::Z,
        glam::Vec3::ZERO,
    ));
    renderer.set_sculpt_tool(&SculptToolUniform {
        model: Mat4::IDENTITY.to_cols_array(),
        color: [0.2, 0.8, 1.0, 1.0],
        opacity: 0.5,
        shape: SculptToolShape::Cone as u32,
        action: [0.0; 2],
    });
    let camera_bg = renderer.camera_bind_group();
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("sculpt live compatibility encoder"),
    });
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sculpt live compatibility pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &color_view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth_view,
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
        });
        renderer.draw_sculpt_tool(&mut pass, &camera_bg, renderer.disabled_clip_bind_group());
    }
    renderer.queue().submit(std::iter::once(encoder.finish()));
    let _ = device.poll(wgpu::PollType::wait_indefinitely());

    assert_eq!(
        renderer.take_gpu_error(),
        None,
        "Sculpt's live volume draw must not submit an incompatible depth pipeline"
    );
}

pub(super) const SCULPT_PROFILE_WIDTH: u32 = 64;
pub(super) const SCULPT_PROFILE_HEIGHT: u32 = 64;
pub(super) const SCULPT_PROFILE_BYTES_PER_ROW: u32 = SCULPT_PROFILE_WIDTH * 4;

pub(super) struct SculptProfileTarget {
    pub(super) color: wgpu::Texture,
    pub(super) color_view: wgpu::TextureView,
    pub(super) depth_view: wgpu::TextureView,
    pub(super) readback: wgpu::Buffer,
}

impl SculptProfileTarget {
    pub(super) fn new(renderer: &crate::Renderer) -> Self {
        let device = renderer.device();
        let size = wgpu::Extent3d {
            width: SCULPT_PROFILE_WIDTH,
            height: SCULPT_PROFILE_HEIGHT,
            depth_or_array_layers: 1,
        };
        // A readback copy needs a single-sample target.
        let color = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sculpt profile readback target"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let depth = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sculpt profile readback depth"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: renderer.depth_format(),
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let color_view = color.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sculpt profile pixels"),
            size: u64::from(SCULPT_PROFILE_BYTES_PER_ROW) * u64::from(SCULPT_PROFILE_HEIGHT),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self {
            color,
            color_view,
            depth_view,
            readback,
        }
    }
}

#[allow(clippy::expect_used)]
pub(super) fn read_sculpt_profile_pixels(
    device: &wgpu::Device,
    readback: &wgpu::Buffer,
) -> Vec<[u8; 4]> {
    use std::sync::mpsc;

    let slice = readback.slice(..);
    let (map_tx, map_rx) = mpsc::sync_channel(1);
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = map_tx.send(result);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("wait for sculpt profile pixels");
    map_rx
        .recv()
        .expect("sculpt profile readback callback")
        .expect("sculpt profile readback maps");
    let mapped = slice
        .get_mapped_range()
        .expect("mapped sculpt profile pixels");
    let pixels = bytemuck::cast_slice(&mapped).to_vec();
    drop(mapped);
    readback.unmap();
    pixels
}

pub(super) fn different_pixels(left: &[[u8; 4]], right: &[[u8; 4]]) -> usize {
    left.iter()
        .zip(right)
        .filter(|(a, b)| a[..3] != b[..3])
        .count()
}
