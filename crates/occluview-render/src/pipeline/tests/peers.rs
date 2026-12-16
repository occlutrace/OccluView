//! Peer renderer isolation tests for camera and clip state.

use std::sync::Arc;

use glam::Vec3;
use occluview_core::{MeshBuilder, Vertex};

use crate::pipeline::record_gpu_fault;
use crate::{
    ClipPlane, GpuCamera, GpuMeshUniform, GpuTexture, PreparedScene, PreparedSceneSource, Renderer,
};

use super::readback::{PeerIsolationTarget, VisiblePixelStats, visible_pixel_stats};

struct PeerDraw<'a> {
    left: &'a Renderer,
    right: &'a Renderer,
    prepared: &'a PreparedScene,
    fallback: &'a GpuTexture,
    left_clip: &'a wgpu::BindGroup,
    right_clip: &'a wgpu::BindGroup,
    target: &'a PeerIsolationTarget,
}

#[allow(
    clippy::expect_used,
    reason = "peer renderer tests assert independent camera and fault state"
)]
fn headless_peers() -> (Renderer, Renderer) {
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
    (left, right)
}

#[allow(
    clippy::expect_used,
    reason = "peer renderer tests assert independent camera and fault state"
)]
fn isolation_scene(left: &Renderer) -> PreparedScene {
    let mut builder = MeshBuilder::new();
    let a = builder.push_vertex(Vertex::at(Vec3::new(-0.7, -0.6, 0.0)).with_normal(Vec3::Z));
    let b = builder.push_vertex(Vertex::at(Vec3::new(0.7, -0.6, 0.0)).with_normal(Vec3::Z));
    let c = builder.push_vertex(Vertex::at(Vec3::new(0.0, 0.7, 0.0)).with_normal(Vec3::Z));
    builder.push_triangle(a, b, c);
    let mesh = builder.build().expect("the isolation triangle is valid");
    PreparedScene::prepare(
        left,
        &[PreparedSceneSource {
            mesh: &mesh,
            uniform: GpuMeshUniform::identity(),
            visible: true,
            wireframe: false,
            contact: None,
        }],
    )
}

fn peer_camera(eye: Vec3) -> GpuCamera {
    GpuCamera::new(
        glam::camera::rh::view::look_at_mat4(eye, Vec3::new(eye.x, 0.0, 0.0), Vec3::Y),
        glam::camera::rh::proj::directx::orthographic(-1.0, 1.0, -1.0, 1.0, 0.1, 10.0),
        Vec3::Z,
        eye,
    )
}

fn record_peer_draw(draw: &PeerDraw<'_>, pane_width: u32, height: u32) -> Vec<[u8; 4]> {
    let left = draw.left;
    let right = draw.right;
    let target = draw.target;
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
        draw.prepared.draw_with_clip(
            &mut pass,
            crate::PreparedSceneDrawRequest {
                renderer: left,
                camera_bg: &left.camera_bind_group(),
                fallback_texture_bg: &draw.fallback.bind_group,
                clip_bg: draw.left_clip,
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
        draw.prepared.draw_with_clip(
            &mut pass,
            crate::PreparedSceneDrawRequest {
                renderer: right,
                camera_bg: &right.camera_bind_group(),
                fallback_texture_bg: &draw.fallback.bind_group,
                clip_bg: draw.right_clip,
            },
        );
    }
    target.copy_to_buffer(&mut encoder);
    left.queue().submit(std::iter::once(encoder.finish()));
    target.read(device)
}

fn assert_peer_pane_stats(
    left_stats: &VisiblePixelStats,
    right_stats: &VisiblePixelStats,
    pane_width: u32,
    target_width: u32,
) {
    assert!(left_stats.count > 0, "the clipped left pane still draws");
    assert!(
        right_stats.count > left_stats.count * 3 / 2,
        "the right pane has no clipping, left={left_stats:?}, right={right_stats:?}"
    );
    assert!(
        left_stats.mean_x > f64::from(pane_width) * 0.56,
        "the left camera and +X clip plane should leave the right half: {left_stats:?}, \
         target width {target_width}"
    );
    assert!(
        right_stats.mean_x < f64::from(pane_width) * 0.44,
        "the right camera should independently pan the full triangle left: {right_stats:?}, \
         target width {target_width}"
    );
}

/// Peers share one device submission; catches camera/clip uniform aliasing.
#[test]
#[allow(
    clippy::expect_used,
    reason = "peer renderer tests assert independent camera and fault state"
)]
fn renderer_peers_keep_camera_and_clip_state_independent_in_one_submission() {
    let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
    let (left, right) = headless_peers();
    let prepared = isolation_scene(&left);
    let fallback = GpuTexture::fallback(&left, left.device(), left.queue());

    let pane_width = 64;
    let height = 64;
    let target_width = pane_width * 2;
    left.set_point_splat_viewport(pane_width, height);
    right.set_point_splat_viewport(pane_width, height);
    // Both writes precede the same submission; each peer must see its own camera.
    left.set_camera(&peer_camera(Vec3::new(-0.25, 0.0, 3.0)));
    right.set_camera(&peer_camera(Vec3::new(0.25, 0.0, 3.0)));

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
    let draw = PeerDraw {
        left: &left,
        right: &right,
        prepared: &prepared,
        fallback: &fallback,
        left_clip: &left_clip,
        right_clip: &right_clip,
        target: &target,
    };
    let pixels = record_peer_draw(&draw, pane_width, height);
    let left_stats = visible_pixel_stats(&pixels, target_width, pane_width, 0);
    let right_stats = visible_pixel_stats(&pixels, target_width, pane_width, pane_width);
    assert_peer_pane_stats(&left_stats, &right_stats, pane_width, target_width);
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
