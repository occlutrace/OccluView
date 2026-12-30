//! Live-pass and vertex-layout compatibility tests for sculpt pipelines.

use core::mem::{offset_of, size_of};
use std::sync::{Arc, atomic::Ordering};

use glam::Mat4;
use occluview_core::Vertex;

use crate::{GpuCamera, SculptToolShape, SculptToolUniform};

fn draw_sculpt_into_a_live_shaped_pass(renderer: &crate::Renderer) {
    let device = renderer.device();
    let (color_view, depth_view) = create_live_pass_targets(renderer, device);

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
        ..SculptToolUniform::hidden()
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
    drop(device.poll(wgpu::PollType::wait_indefinitely()));

    assert_eq!(
        renderer.take_gpu_error(),
        None,
        "Sculpt's live volume draw must not submit an incompatible depth pipeline"
    );
}

fn create_live_pass_targets(
    renderer: &crate::Renderer,
    device: &wgpu::Device,
) -> (wgpu::TextureView, wgpu::TextureView) {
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
    (color_view, depth_view)
}

#[test]
#[allow(
    clippy::expect_used,
    reason = "live pass tests assert pipeline compatibility and clamped state"
)]
fn sculpt_tool_pipeline_is_compatible_with_the_live_depth_pass() {
    let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
    let renderer = pollster::block_on(crate::Renderer::new_headless(
        wgpu::TextureFormat::Rgba8Unorm,
    ))
    .expect("a headless renderer");

    assert_eq!(
        renderer.depth_format(),
        wgpu::TextureFormat::Depth24PlusStencil8,
        "the live pass is Depth24PlusStencil8, so every pipeline in it must declare the same"
    );
    draw_sculpt_into_a_live_shaped_pass(&renderer);
}

#[test]
#[allow(
    clippy::expect_used,
    reason = "live pass tests assert pipeline compatibility and clamped state"
)]
fn sculpt_tool_pipeline_is_compatible_with_a_multisampled_live_pass() {
    let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
    let single = pollster::block_on(crate::Renderer::new_headless(
        wgpu::TextureFormat::Rgba8Unorm,
    ))
    .expect("a headless renderer");
    single
        .wait_for_queue_idle()
        .expect("the headless renderer polls");
    assert_eq!(
        single.take_gpu_error(),
        None,
        "renderer construction must not record a GPU error"
    );
    let device = Arc::clone(&single.device);
    let queue = Arc::clone(&single.queue);

    // Skip when the adapter cannot create 4x targets.
    let size = wgpu::Extent3d {
        width: 32,
        height: 24,
        depth_or_array_layers: 1,
    };
    let probe = |label: &'static str, format: wgpu::TextureFormat| {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size,
            mip_level_count: 1,
            sample_count: 4,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        drop(device.poll(wgpu::PollType::wait_indefinitely()));
        texture
    };
    let color_probe = probe(
        "live multisample color probe",
        wgpu::TextureFormat::Rgba8Unorm,
    );
    let depth_probe = probe("live multisample depth probe", crate::live_depth_format());
    drop((color_probe, depth_probe));
    if let Some(error) = single.take_gpu_error() {
        // This adapter does not use the multisampled profile; the single-sample test covers it.
        let reason = format!("adapter cannot create 4x live targets: {error}");
        occluview_core::test_support::report_gpu_test_skip(
            "sculpt_tool_pipeline_is_compatible_with_a_multisampled_live_pass",
            &reason,
        );
        return;
    }

    let multisampled = crate::Renderer::with_shared_device_sample_count(
        device,
        queue,
        wgpu::TextureFormat::Rgba8Unorm,
        4,
    )
    .expect("a multisampled renderer");
    assert_eq!(multisampled.sample_count(), 4);
    draw_sculpt_into_a_live_shaped_pass(&multisampled);
}

#[test]
#[allow(
    clippy::expect_used,
    reason = "live pass tests assert pipeline compatibility and clamped state"
)]
fn a_zero_sample_count_is_treated_as_one() {
    let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
    let single = pollster::block_on(crate::Renderer::new_headless(
        wgpu::TextureFormat::Rgba8Unorm,
    ))
    .expect("a headless renderer");
    let clamped = crate::Renderer::with_shared_device_sample_count(
        Arc::clone(&single.device),
        Arc::clone(&single.queue),
        wgpu::TextureFormat::Rgba8Unorm,
        0,
    )
    .expect("a single-sample renderer");

    assert_eq!(clamped.sample_count(), 1);
    assert_eq!(
        clamped.take_gpu_error(),
        None,
        "sample count 0 must be clamped before the pipelines are built"
    );
}

#[test]
fn point_instance_layout_matches_the_cpu_vertex() {
    let layout = crate::pipeline::point_instance_layout();
    assert_eq!(layout.array_stride, size_of::<Vertex>() as u64);
    assert_eq!(layout.step_mode, wgpu::VertexStepMode::Instance);

    let expected = [
        (
            offset_of!(Vertex, position),
            0,
            wgpu::VertexFormat::Float32x3,
        ),
        (offset_of!(Vertex, normal), 1, wgpu::VertexFormat::Float32x3),
        (offset_of!(Vertex, color), 2, wgpu::VertexFormat::Uint8x4),
        (offset_of!(Vertex, uv), 3, wgpu::VertexFormat::Float32x2),
    ];
    assert_eq!(layout.attributes.len(), expected.len());
    for (attribute, (offset, shader_location, format)) in layout.attributes.iter().zip(expected) {
        assert_eq!(
            (
                attribute.offset,
                attribute.shader_location,
                attribute.format
            ),
            (offset as u64, shader_location, format)
        );
    }
}

#[test]
fn cap_vertex_layout_matches_the_cap_shader_vertex_input() {
    let layout = crate::pipeline::cap_vertex_layout();
    assert_eq!(layout.array_stride, 12);
    assert_eq!(layout.step_mode, wgpu::VertexStepMode::Vertex);
    assert_eq!(layout.attributes.len(), 1);
    let attribute = layout.attributes[0];
    assert_eq!(attribute.offset, 0);
    assert_eq!(attribute.shader_location, 0);
    assert_eq!(attribute.format, wgpu::VertexFormat::Float32x3);
}

#[test]
#[allow(
    clippy::expect_used,
    reason = "live pass tests assert pipeline compatibility and clamped state"
)]
fn zero_point_splat_viewport_is_clamped_to_one() {
    let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
    let renderer = pollster::block_on(crate::Renderer::new_headless(
        wgpu::TextureFormat::Rgba8Unorm,
    ))
    .expect("a headless renderer");

    renderer.set_point_splat_viewport(0, 0);
    assert_eq!(
        f32::from_bits(
            renderer
                .point_splat_viewport_width_bits
                .load(Ordering::Relaxed)
        ),
        1.0,
        "zero width clamps to one pixel"
    );
    assert_eq!(
        f32::from_bits(
            renderer
                .point_splat_viewport_height_bits
                .load(Ordering::Relaxed)
        ),
        1.0,
        "zero height clamps to one pixel"
    );
}
