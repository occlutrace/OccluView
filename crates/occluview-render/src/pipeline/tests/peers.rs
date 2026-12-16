//! Peer renderer isolation tests for camera and clip state.

use std::sync::Arc;

use glam::Vec3;
use occluview_core::{MeshBuilder, Vertex};

use crate::pipeline::record_gpu_fault;
use crate::{
    ClipPlane, GpuCamera, GpuMeshUniform, GpuTexture, PreparedScene, PreparedSceneSource, Renderer,
};

use super::readback::{PeerIsolationTarget, visible_pixel_stats};

/// Peers share one device submission; catches camera/clip uniform aliasing.
#[test]
#[allow(
    clippy::expect_used,
    reason = "peer renderer tests assert independent camera and fault state"
)]
#[allow(
    clippy::too_many_lines,
    reason = "one test renders two renderer peers in one submission"
)]
fn renderer_peers_keep_camera_and_clip_state_independent_in_one_submission() {
    let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
    let left = pollster::block_on(Renderer::new_headless(wgpu::TextureFormat::Rgba8Unorm))
        .expect("a headless renderer");
    let right = left.new_peer().expect("a peer renderer");
    assert!(
        std::ptr::eq(left.device(), right.device()),
        "peers must share the same wgpu device"
    );
    assert!(
        std::ptr::eq(left.queue(), right.queue()),
        "peers must use one ordered queue"
    );
    assert!(
        Arc::ptr_eq(&left.gpu_error, &right.gpu_error)
            && Arc::ptr_eq(&left.gpu_faulted, &right.gpu_faulted),
        "one physical device must have one error and fault owner"
    );

    let mut builder = MeshBuilder::new();
    let a = builder.push_vertex(Vertex::at(Vec3::new(-0.7, -0.6, 0.0)).with_normal(Vec3::Z));
    let b = builder.push_vertex(Vertex::at(Vec3::new(0.7, -0.6, 0.0)).with_normal(Vec3::Z));
    let c = builder.push_vertex(Vertex::at(Vec3::new(0.0, 0.7, 0.0)).with_normal(Vec3::Z));
    builder.push_triangle(a, b, c);
    let mesh = builder.build().expect("the isolation triangle is valid");
    let prepared = PreparedScene::prepare(
        &left,
        &[PreparedSceneSource {
            mesh: &mesh,
            uniform: GpuMeshUniform::identity(),
            visible: true,
            wireframe: false,
            contact: None,
        }],
    );
    let fallback = GpuTexture::fallback(&left, left.device(), left.queue());

    let pane_width = 64;
    let height = 64;
    let target_width = pane_width * 2;
    left.set_point_splat_viewport(pane_width, height);
    right.set_point_splat_viewport(pane_width, height);
    let left_eye = Vec3::new(-0.25, 0.0, 3.0);
    let right_eye = Vec3::new(0.25, 0.0, 3.0);
    let make_camera = |eye: Vec3| {
        GpuCamera::new(
            glam::camera::rh::view::look_at_mat4(eye, Vec3::new(eye.x, 0.0, 0.0), Vec3::Y),
            glam::camera::rh::proj::directx::orthographic(-1.0, 1.0, -1.0, 1.0, 0.1, 10.0),
            Vec3::Z,
            eye,
        )
    };
    // Both writes precede the same submission; each peer must see its own camera.
    left.set_camera(&make_camera(left_eye));
    right.set_camera(&make_camera(right_eye));

    let left_clip_buffer = left.clip_uniform_buffer();
    let right_clip_buffer = right.clip_uniform_buffer();
    left.queue().write_buffer(
        &left_clip_buffer,
        0,
        bytemuck::bytes_of(&ClipPlane::new([1.0, 0.0, 0.0], 0.0)),
    );
    right.queue().write_buffer(
        &right_clip_buffer,
        0,
        bytemuck::bytes_of(&ClipPlane::disabled()),
    );
    let left_clip = left.clip_bind_group(&left_clip_buffer);
    let right_clip = right.clip_bind_group(&right_clip_buffer);
    let target = PeerIsolationTarget::new(&left, target_width, height);

    let device = left.device();
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("two viewport isolation encoder"),
    });
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("two peer isolation viewports"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.color_view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.depth_view,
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
        pass.set_viewport(0.0, 0.0, pane_width as f32, height as f32, 0.0, 1.0);
        pass.set_scissor_rect(0, 0, pane_width, height);
        prepared.draw_with_clip(
            &mut pass,
            crate::PreparedSceneDrawRequest {
                renderer: &left,
                camera_bg: &left.camera_bind_group(),
                fallback_texture_bg: &fallback.bind_group,
                clip_bg: &left_clip,
            },
        );
        pass.set_viewport(
            pane_width as f32,
            0.0,
            pane_width as f32,
            height as f32,
            0.0,
            1.0,
        );
        pass.set_scissor_rect(pane_width, 0, pane_width, height);
        prepared.draw_with_clip(
            &mut pass,
            crate::PreparedSceneDrawRequest {
                renderer: &right,
                camera_bg: &right.camera_bind_group(),
                fallback_texture_bg: &fallback.bind_group,
                clip_bg: &right_clip,
            },
        );
    }
    target.copy_to_buffer(&mut encoder);
    left.queue().submit(std::iter::once(encoder.finish()));

    let pixels = target.read(device);
    let left_stats = visible_pixel_stats(&pixels, target_width, pane_width, 0);
    let right_stats = visible_pixel_stats(&pixels, target_width, pane_width, pane_width);
    assert!(left_stats.count > 0, "the clipped left pane still draws");
    assert!(
        right_stats.count > left_stats.count * 3 / 2,
        "the right pane has no clipping, left={left_stats:?}, right={right_stats:?}"
    );
    assert!(
        left_stats.mean_x > f64::from(pane_width) * 0.56,
        "the left camera and +X clip plane should leave the right half: {left_stats:?}"
    );
    assert!(
        right_stats.mean_x < f64::from(pane_width) * 0.44,
        "the right camera should independently pan the full triangle left: {right_stats:?}"
    );
    assert_eq!(left.take_gpu_error(), None, "the peer draw is valid");
}

/// A faulted device must not hand out another viewport.
#[test]
#[allow(
    clippy::expect_used,
    reason = "peer renderer tests assert independent camera and fault state"
)]
fn new_peer_refuses_a_faulted_device() {
    let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
    let renderer = pollster::block_on(Renderer::new_headless(wgpu::TextureFormat::Rgba8Unorm))
        .expect("a headless renderer");
    record_gpu_fault(
        &renderer.gpu_error,
        &renderer.gpu_faulted,
        "device lost".to_string(),
    );

    let error = renderer
        .new_peer()
        .err()
        .expect("a faulted device must not create a viewport");
    assert!(
        error.to_string().contains("faulted"),
        "the refusal names the device fault: {error}"
    );
}
