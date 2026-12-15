//! A prepared scene drawn into a caller-owned render pass.
//!
//! Covers a renderer built from shared device and queue handles and the adapter
//! expectation (`WGPU_BACKEND`, `WGPU_ADAPTER_NAME`) of the test lane.

#![allow(
    clippy::expect_used,
    reason = "prepared-scene pass tests assert render setup and pixel output"
)]

mod common;

use std::sync::{mpsc, Arc};

use occluview_core::test_support::render_triangle_mesh;
use occluview_render::{
    GpuCamera, GpuTexture, Offscreen, PreparedScene, PreparedSceneSource, Renderer,
};

use common::{camera_at, gpu_test_lock, identity_uniform};

const SHARED_WIDTH: u32 = 32;

const SHARED_HEIGHT: u32 = 24;

const RGBA_BYTES_PER_PIXEL: usize = 4;

/// `bytes_per_row` in a texture-to-buffer copy must be a multiple of 256.
const SHARED_PADDED_BYTES_PER_ROW: u32 = 256;

/// Draw `prepared` into a test-owned pass and return the readback buffer.
fn draw_prepared_scene_into_readback(
    renderer: &Renderer,
    prepared: &PreparedScene,
    camera: &GpuCamera,
) -> wgpu::Buffer {
    let device = renderer.device();
    let queue = renderer.queue();
    let (color, color_view) = shared_color_target(device);
    let (_depth, depth_view) = shared_depth_target(renderer);
    let readback = shared_readback_buffer(device);
    let fallback = GpuTexture::fallback(renderer, device, queue);

    renderer.set_camera(camera);
    let camera_bg = renderer.camera_bind_group();
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("shared-device prepared scene encoder"),
    });
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("shared-device prepared scene pass"),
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
        prepared.draw(renderer, &mut pass, &camera_bg, &fallback.bind_group);
    }
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &color,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(SHARED_PADDED_BYTES_PER_ROW),
                rows_per_image: Some(SHARED_HEIGHT),
            },
        },
        wgpu::Extent3d {
            width: SHARED_WIDTH,
            height: SHARED_HEIGHT,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(std::iter::once(encoder.finish()));
    readback
}

fn renderer_from_shared_handles(owner: &Renderer) -> Renderer {
    let device = Arc::new(owner.device().clone());
    let queue = Arc::new(owner.queue().clone());
    Renderer::with_shared_device_sample_count(
        Arc::clone(&device),
        Arc::clone(&queue),
        wgpu::TextureFormat::Rgba8Unorm,
        1,
    )
    .expect("renderer from shared device and queue")
}

/// Parse `WGPU_BACKEND` the way wgpu does: a comma-separated backend list.
fn backends_from_env_value(value: &str) -> Option<wgpu::Backends> {
    let backends = wgpu::Backends::from_comma_list(value);
    (!backends.is_empty()).then_some(backends)
}

fn assert_adapter_matches_test_environment(device: &wgpu::Device) {
    let info = device.adapter_info();
    if let Ok(expected) = std::env::var("WGPU_BACKEND") {
        if !expected.trim().is_empty() {
            let expected_backends = backends_from_env_value(&expected);
            assert!(
                expected_backends.is_some(),
                "WGPU_BACKEND={expected:?} selects no known backend; use wgpu's comma-separated backend names"
            );
            let expected_backends =
                expected_backends.expect("the backend expectation was checked above");
            assert!(
                expected_backends.contains(wgpu::Backends::from(info.backend)),
                "WGPU_BACKEND={expected:?} is a test expectation, but the production renderer selected backend {:?} on adapter {:?}",
                info.backend, info.name
            );
        }
    }
    if let Ok(expected) = std::env::var("WGPU_ADAPTER_NAME") {
        if !expected.trim().is_empty() {
            assert!(
                info.name
                    .to_ascii_lowercase()
                    .contains(&expected.trim().to_ascii_lowercase()),
                "WGPU_ADAPTER_NAME={expected:?} is a test expectation, but the production renderer selected adapter {:?} on backend {:?}",
                info.name,
                info.backend
            );
        }
    }
}

fn shared_color_target(device: &wgpu::Device) -> (wgpu::Texture, wgpu::TextureView) {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shared-device prepared scene color"),
        size: wgpu::Extent3d {
            width: SHARED_WIDTH,
            height: SHARED_HEIGHT,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let color_view = color.create_view(&wgpu::TextureViewDescriptor::default());
    (color, color_view)
}

fn shared_depth_target(renderer: &Renderer) -> (wgpu::Texture, wgpu::TextureView) {
    let depth = renderer.device().create_texture(&wgpu::TextureDescriptor {
        label: Some("shared-device prepared scene depth"),
        size: wgpu::Extent3d {
            width: SHARED_WIDTH,
            height: SHARED_HEIGHT,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: renderer.depth_format(),
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
    (depth, depth_view)
}

fn shared_readback_buffer(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("shared-device prepared scene readback"),
        size: u64::from(SHARED_PADDED_BYTES_PER_ROW) * u64::from(SHARED_HEIGHT),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn count_lit_shared_pixels(renderer: &Renderer, readback: &wgpu::Buffer) -> usize {
    let slice = readback.slice(..);
    let (map_tx, map_rx) = mpsc::sync_channel(1);
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = map_tx.send(result);
    });
    renderer
        .device()
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("wait for shared-device readback");
    map_rx
        .recv()
        .expect("shared-device map callback")
        .expect("shared-device map succeeds");
    let mapped = slice
        .get_mapped_range()
        .expect("shared-device mapped range");
    let row_bytes = SHARED_WIDTH as usize * RGBA_BYTES_PER_PIXEL;
    let lit_pixels = (0..SHARED_HEIGHT as usize)
        .flat_map(|row| {
            let start = row * SHARED_PADDED_BYTES_PER_ROW as usize;
            mapped[start..start + row_bytes]
                .as_chunks::<RGBA_BYTES_PER_PIXEL>()
                .0
                .iter()
        })
        .filter(|pixel| pixel[0] != 0 || pixel[1] != 0 || pixel[2] != 0)
        .count();
    drop(mapped);
    readback.unmap();
    lit_pixels
}

#[test]
fn prepared_scene_draws_into_existing_render_pass() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let cam = camera_at(2.0);
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let prepared = offscreen.prepare_scene(&[PreparedSceneSource {
        mesh: &mesh,
        uniform: identity_uniform([0.9, 0.95, 1.0, 1.0], 1.0),
        visible: true,
        wireframe: false,
        contact: None,
    }]);
    let renderer = offscreen.renderer();

    let readback = draw_prepared_scene_into_readback(renderer, &prepared, &cam);
    let lit_pixels = count_lit_shared_pixels(renderer, &readback);

    assert!(
        lit_pixels > 16,
        "a prepared scene drawn into a caller-owned pass must light pixels, got {lit_pixels}"
    );
    assert!(
        renderer.take_gpu_error().is_none(),
        "drawing into a caller-owned pass must not raise a wgpu error"
    );
}

#[test]
fn shared_device_renderer_submits_and_reads_back_a_prepared_scene() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let owner = pollster::block_on(Renderer::new_headless(wgpu::TextureFormat::Rgba8Unorm))
        .expect("headless renderer init");
    assert_adapter_matches_test_environment(owner.device());
    let renderer = renderer_from_shared_handles(&owner);
    let prepared = PreparedScene::prepare(
        &renderer,
        &[PreparedSceneSource {
            mesh: &mesh,
            uniform: identity_uniform([0.9, 0.95, 1.0, 1.0], 1.0),
            visible: true,
            wireframe: false,
            contact: None,
        }],
    );
    let readback = draw_prepared_scene_into_readback(&renderer, &prepared, &camera_at(2.0));
    let lit_pixels = count_lit_shared_pixels(&renderer, &readback);

    assert!(
        lit_pixels > 16,
        "shared-device prepared scene should produce readable pixels, got {lit_pixels}"
    );
    assert!(
        renderer.take_gpu_error().is_none(),
        "shared device and queue must not trigger a wgpu validation mismatch"
    );
}

#[test]
fn backend_expectation_accepts_a_comma_separated_list() {
    let both = backends_from_env_value("vulkan,gl").expect("a comma-separated list is valid");
    assert!(both.contains(wgpu::Backends::from(wgpu::Backend::Vulkan)));
    assert!(both.contains(wgpu::Backends::from(wgpu::Backend::Gl)));
    assert!(backends_from_env_value("not-a-backend").is_none());
}
