//! Sculpt tool, feedback, and footprint rendering tests.

use glam::{Mat4, Vec3};

use occluview_core::{Mesh, Vertex};

use crate::gpu::GpuMesh;
use crate::pipeline::SculptSurfaceFeedbackBindings;
use crate::{
    GpuCamera, GpuMeshUniform, Renderer, SculptBrushUniform, SculptFeedbackStyle, SculptToolShape,
    SculptToolUniform,
};

use super::readback::{
    SCULPT_PROFILE_HEIGHT, SCULPT_PROFILE_WIDTH, SculptProfileTarget, count_different_rgb_pixels,
    render_profile_target,
};

#[test]
#[allow(
    clippy::expect_used,
    reason = "sculpt pipeline tests assert rendered profiles and helper setup"
)]
fn sculpt_tool_actions_render_distinct_body_profiles() {
    let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
    let renderer = pollster::block_on(Renderer::new_headless(wgpu::TextureFormat::Rgba8Unorm))
        .expect("a headless renderer");
    let add = render_sculpt_tool_profile(&renderer, SculptToolShape::Cone, [0.0, 0.0]);
    let remove = render_sculpt_tool_profile(&renderer, SculptToolShape::Cone, [1.0, 0.0]);
    let iron = render_sculpt_tool_profile(&renderer, SculptToolShape::Cone, [0.0, 1.0]);

    assert!(
        count_different_rgb_pixels(&add, &remove) > 16,
        "Add and Remove bodies match"
    );
    assert!(
        count_different_rgb_pixels(&add, &iron) > 16,
        "Add and iron bodies match"
    );
    assert!(
        count_different_rgb_pixels(&remove, &iron) > 16,
        "Remove and iron bodies match"
    );
}

#[test]
#[allow(
    clippy::expect_used,
    reason = "sculpt pipeline tests assert rendered profiles and helper setup"
)]
fn sculpt_tool_shapes_render_distinct_body_profiles() {
    let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
    let renderer = pollster::block_on(Renderer::new_headless(wgpu::TextureFormat::Rgba8Unorm))
        .expect("a headless renderer");
    let cone = render_sculpt_tool_profile(&renderer, SculptToolShape::Cone, [0.0, 0.0]);
    let cylinder = render_sculpt_tool_profile(&renderer, SculptToolShape::Cylinder, [0.0, 0.0]);
    let knife = render_sculpt_tool_profile(&renderer, SculptToolShape::Knife, [0.0, 0.0]);
    assert!(
        count_different_rgb_pixels(&cone, &cylinder) > 16,
        "Cone and Cylinder bodies match"
    );
    assert!(
        count_different_rgb_pixels(&cone, &knife) > 16,
        "Cone and Knife bodies match"
    );
    assert!(
        count_different_rgb_pixels(&cylinder, &knife) > 16,
        "Cylinder and Knife bodies match"
    );
}

fn render_sculpt_tool_profile(
    renderer: &Renderer,
    shape: SculptToolShape,
    action: [f32; 2],
) -> Vec<[u8; 4]> {
    let target = SculptProfileTarget::new(renderer);

    let eye = Vec3::new(3.0, 0.0, 0.4);
    let camera = GpuCamera::new(
        glam::camera::rh::view::look_at_mat4(eye, Vec3::new(0.0, 0.0, 0.4), Vec3::Y),
        glam::camera::rh::proj::directx::orthographic(-1.2, 1.2, -1.2, 1.2, 0.1, 10.0),
        Vec3::new(1.0, 1.0, 2.0),
        eye,
    );
    renderer.set_camera(&camera);
    renderer.set_sculpt_tool(&SculptToolUniform {
        model: Mat4::from_scale(Vec3::new(0.55, 0.55, 0.8)).to_cols_array(),
        color: [0.9, 0.9, 0.9, 1.0],
        opacity: 0.8,
        shape: shape as u32,
        action,
    });

    render_profile_target(
        renderer,
        &target,
        (
            "sculpt profile readback encoder",
            "sculpt profile readback pass",
        ),
        wgpu::Color::BLACK,
        |pass| {
            renderer.draw_sculpt_tool(
                pass,
                &renderer.camera_bind_group(),
                renderer.disabled_clip_bind_group(),
            );
        },
    )
}

#[test]
#[allow(
    clippy::expect_used,
    reason = "sculpt pipeline tests assert rendered profiles and helper setup"
)]
fn sculpt_footprint_tints_light_and_dark_surfaces_without_changing_alpha() {
    let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
    let renderer = pollster::block_on(Renderer::new_headless(wgpu::TextureFormat::Rgba8Unorm))
        .expect("a headless renderer");
    let center =
        (SCULPT_PROFILE_HEIGHT / 2 * SCULPT_PROFILE_WIDTH + SCULPT_PROFILE_WIDTH / 2) as usize;
    for light_ground in [false, true] {
        let baseline = render_sculpt_feedback_ground(
            &renderer,
            light_ground,
            false,
            SculptFeedbackStyle::Solid,
        );
        let marked = render_sculpt_feedback_ground(
            &renderer,
            light_ground,
            true,
            SculptFeedbackStyle::Solid,
        );
        for (index, (pixel, original)) in marked.iter().zip(&baseline).enumerate() {
            let x = u32::try_from(index % SCULPT_PROFILE_WIDTH as usize).expect("pixel column");
            let y = u32::try_from(index / SCULPT_PROFILE_WIDTH as usize).expect("pixel row");
            let x = (f64::from(x) + 0.5) * 2.0 / f64::from(SCULPT_PROFILE_WIDTH) - 1.0;
            let y = (f64::from(y) + 0.5) * 2.0 / f64::from(SCULPT_PROFILE_HEIGHT) - 1.0;
            // The half-unit stamp and its antialiased hairline fit well
            // within this radius; every pixel farther out stays untouched.
            if x * x + y * y > 0.65 * 0.65 {
                assert_eq!(pixel, original, "pixel {index} lies outside the brush");
            }
        }
        assert!(
            marked.iter().zip(&baseline).all(|(a, b)| a[3] == b[3]),
            "the material's alpha must survive the feedback pass"
        );
        if light_ground {
            assert!(
                marked[center][..3].iter().all(|channel| *channel < 240),
                "a dark Smooth footprint must remain visible on white: {:?}",
                marked[center]
            );
        } else {
            assert!(
                marked[center][..3].iter().all(|channel| *channel > 0),
                "the same footprint must remain visible on black"
            );
        }
    }
    assert_eq!(renderer.take_gpu_error(), None);
}

#[test]
#[allow(
    clippy::expect_used,
    reason = "sculpt pipeline tests assert rendered profiles and helper setup"
)]
fn sculpt_feedback_styles_render_distinct_rims() {
    let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
    let renderer = pollster::block_on(Renderer::new_headless(wgpu::TextureFormat::Rgba8Unorm))
        .expect("a headless renderer");
    let solid = render_sculpt_feedback_ground(&renderer, false, true, SculptFeedbackStyle::Solid);
    let dashed = render_sculpt_feedback_ground(&renderer, false, true, SculptFeedbackStyle::Dashed);
    assert!(
        count_different_rgb_pixels(&solid, &dashed) > 16,
        "Solid and Dashed rims match"
    );
}

fn render_sculpt_feedback_ground(
    renderer: &Renderer,
    light_ground: bool,
    visible: bool,
    edge_style: SculptFeedbackStyle,
) -> Vec<[u8; 4]> {
    let target = SculptProfileTarget::new(renderer);
    let (gpu_mesh, mesh_bg) = prepare_sculpt_feedback_ground(renderer, visible, edge_style);
    let camera_bg = renderer.camera_bind_group();
    let ground = if light_ground { 1.0 } else { 0.0 };
    render_profile_target(
        renderer,
        &target,
        (
            "sculpt feedback ground readback",
            "sculpt feedback on a rendered ground",
        ),
        wgpu::Color {
            r: ground,
            g: ground,
            b: ground,
            a: 0.4,
        },
        |pass| {
            renderer.draw_sculpt_surface_feedback(
                pass,
                SculptSurfaceFeedbackBindings {
                    camera_bg: &camera_bg,
                    mesh_bg: &mesh_bg,
                    clip_bg: renderer.disabled_clip_bind_group(),
                    mesh: &gpu_mesh,
                },
            );
        },
    )
}

#[allow(
    clippy::expect_used,
    reason = "sculpt pipeline tests assert rendered profiles and helper setup"
)]
fn prepare_sculpt_feedback_ground(
    renderer: &Renderer,
    visible: bool,
    edge_style: SculptFeedbackStyle,
) -> (GpuMesh, wgpu::BindGroup) {
    let device = renderer.device();
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::new(-1.0, -1.0, 0.5)),
            Vertex::at(Vec3::new(1.0, -1.0, 0.5)),
            Vertex::at(Vec3::new(1.0, 1.0, 0.5)),
            Vertex::at(Vec3::new(-1.0, 1.0, 0.5)),
        ],
        vec![0, 1, 2, 0, 2, 3],
    )
    .expect("a plane carrying a surface footprint");
    let gpu_mesh = GpuMesh::upload(device, renderer.queue(), &mesh);
    let uniform_buffer = renderer.mesh_uniform_buffer();
    renderer.queue().write_buffer(
        &uniform_buffer,
        0,
        bytemuck::bytes_of(&GpuMeshUniform::identity()),
    );
    let mesh_bg = renderer.mesh_bind_group(&uniform_buffer);
    renderer.set_camera(&GpuCamera::new(
        Mat4::IDENTITY,
        Mat4::IDENTITY,
        Vec3::Z,
        Vec3::Z * 2.0,
    ));
    let mut brush = SculptBrushUniform::hidden();
    brush.visible = u32::from(visible);
    brush.edge_style = edge_style as u32;
    brush.center = [0.0, 0.0, 0.5];
    brush.radius = 0.5;
    brush.color = [0.1, 0.1, 0.1, 1.0];
    brush.intensity = 0.035;
    renderer.set_sculpt_brush(&brush);
    (gpu_mesh, mesh_bg)
}
