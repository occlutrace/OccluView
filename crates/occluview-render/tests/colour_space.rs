//! Color tests for texture, vertex color and layer tint through an unencoded RGBA8 target.

#![allow(clippy::expect_used)]

mod common;

use std::sync::MutexGuard;

use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, MeshTexture, Vertex};
use occluview_render::{GpuMeshUniform, GpuTexture, Offscreen};

use common::{
    camera_looking_at_origin, dark_thumbnail_spec, test_render_deadline, textured_triangle_mesh,
};

fn gpu_test_lock() -> MutexGuard<'static, ()> {
    common::gpu_test_lock_for("colour-space GPU test lock is not poisoned")
}

fn vertex_triangle_mesh(rgba: [u8; 4]) -> Mesh {
    let mut builder = MeshBuilder::new();
    let a = builder.push_vertex(
        Vertex::at(Vec3::new(-0.5, -0.5, 0.0))
            .with_normal(Vec3::Z)
            .with_color(rgba),
    );
    let c = builder.push_vertex(
        Vertex::at(Vec3::new(0.5, -0.5, 0.0))
            .with_normal(Vec3::Z)
            .with_color(rgba),
    );
    let d = builder.push_vertex(
        Vertex::at(Vec3::new(0.0, 0.5, 0.0))
            .with_normal(Vec3::Z)
            .with_color(rgba),
    );
    builder.push_triangle(a, c, d);
    builder.build().expect("valid vertex-coloured mesh")
}

fn uniform_texture(rgba: [u8; 4]) -> MeshTexture {
    MeshTexture::new(1, 1, rgba.to_vec())
}

/// Render one mesh to a dark thumbnail through the shared offscreen path.
fn render_single_mesh(
    mesh: &Mesh,
    uniform: &GpuMeshUniform,
    texture: Option<&MeshTexture>,
) -> Vec<u8> {
    let _gpu = gpu_test_lock();
    let cam = camera_looking_at_origin();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let gpu_texture = texture.map(|texture| {
        GpuTexture::upload(
            offscreen.renderer(),
            offscreen.renderer().device(),
            offscreen.renderer().queue(),
            texture,
        )
    });
    let entries = [occluview_render::SceneDrawEntry {
        mesh,
        uniform,
        texture: gpu_texture.as_ref(),
    }];
    pollster::block_on(offscreen.render_scene_with_deadline(
        &entries,
        &cam,
        dark_thumbnail_spec(),
        test_render_deadline(),
    ))
    .expect("render scene")
}

fn render_uniform_textured(texture: &MeshTexture) -> Vec<u8> {
    let mesh = textured_triangle_mesh();
    let uniform = GpuMeshUniform {
        has_texture: 1,
        ..GpuMeshUniform::identity()
    };
    render_single_mesh(&mesh, &uniform, Some(texture))
}

/// Lit pixel count, and how many of those lit pixels keep channel `first`
/// above channel `second`.
fn channel_order_counts(pixels: &[u8], first: usize, second: usize) -> (usize, usize) {
    let mut lit = 0;
    let mut ordered = 0;
    for px in pixels.as_chunks::<4>().0 {
        if px[0] < 12 && px[1] < 12 && px[2] < 12 {
            continue;
        }
        lit += 1;
        if px[first] > px[second] {
            ordered += 1;
        }
    }
    (lit, ordered)
}

/// Channel order survives; uploads are `Rgba8Unorm`, not sRGB-typed.
#[test]
fn textured_render_preserves_channel_order() {
    let warm = render_uniform_textured(&uniform_texture([250, 240, 225, 255]));
    let (warm_lit, warm_ok) = channel_order_counts(&warm, 0, 2);
    assert!(warm_lit > 50, "warm-white triangle rendered almost nothing");
    assert_eq!(
        warm_ok,
        warm_lit,
        "warm-white texture rendered with B>=R on {} of {warm_lit} pixels — a channel swap in the GPU path",
        warm_lit - warm_ok
    );

    let blue = render_uniform_textured(&uniform_texture([0, 0, 255, 255]));
    let (blue_lit, blue_ok) = channel_order_counts(&blue, 2, 0);
    assert!(blue_lit > 50, "blue triangle rendered almost nothing");
    assert_eq!(
        blue_ok,
        blue_lit,
        "pure-blue texture rendered with R>=B on {} of {blue_lit} pixels — a channel swap in the GPU path",
        blue_lit - blue_ok
    );
}

fn render_uniform_vertex_colored(rgba: [u8; 4]) -> Vec<u8> {
    let mesh = vertex_triangle_mesh(rgba);
    let uniform = GpuMeshUniform {
        show_texture: 0,
        ..GpuMeshUniform::identity()
    };
    render_single_mesh(&mesh, &uniform, None)
}

fn brightest_lit_pixel(pixels: &[u8]) -> Option<[u8; 4]> {
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] >= 12 || px[1] >= 12 || px[2] >= 12)
        .max_by_key(|px| u32::from(px[0]) + u32::from(px[1]) + u32::from(px[2]))
        .map(|px| [px[0], px[1], px[2], px[3]])
}

/// A nominal color reaches the screen the same way through a texture and a vertex.
/// `TOLERANCE` covers the lighting difference between branches, not color-space error.
#[test]
fn a_colour_reaches_the_screen_the_same_way_through_a_texture_or_a_vertex() {
    const TOLERANCE: i32 = 20;
    for value in [200_u8, 128, 250] {
        let textured = render_uniform_textured(&uniform_texture([value, value, value, 255]));
        let vertex = render_uniform_vertex_colored([value, value, value, 255]);
        let textured = brightest_lit_pixel(&textured);
        let vertex = brightest_lit_pixel(&vertex);
        assert!(
            textured.is_some() && vertex.is_some(),
            "both paths should render something for {value}"
        );
        let textured = textured.expect("the textured triangle produced a pixel");
        let vertex = vertex.expect("the vertex-coloured triangle produced a pixel");
        for channel in 0..3 {
            let difference = i32::from(textured[channel]) - i32::from(vertex[channel]);
            assert!(
                difference.abs() <= TOLERANCE,
                "nominal {value} rendered as {textured:?} through a texture and \
                 {vertex:?} through a vertex colour: the two paths are not in \
                 the same colour space"
            );
        }
    }
}

fn render_tinted_white(tint: [f32; 4]) -> Vec<u8> {
    let mesh = vertex_triangle_mesh([255, 255, 255, 255]);
    let uniform = GpuMeshUniform {
        tint,
        show_texture: 0,
        ..GpuMeshUniform::identity()
    };
    render_single_mesh(&mesh, &uniform, None)
}

/// A layer tint reaches the screen as the value it holds.
#[test]
fn a_layer_tint_reaches_the_screen_as_the_value_it_holds() {
    const TOLERANCE: f32 = 20.0;
    for tint in [
        [0.03_f32, 0.15, 0.79, 1.0],
        [0.95_f32, 0.53, 0.0, 1.0],
        [0.5_f32, 0.5, 0.5, 1.0],
    ] {
        let rendered = brightest_lit_pixel(&render_tinted_white(tint));
        assert!(rendered.is_some(), "the tinted triangle should render");
        let rendered = rendered.expect("the tinted triangle produced a pixel");
        for channel in 0..3 {
            let expected = (tint[channel] * 255.0).round();
            let difference = f32::from(rendered[channel]) - expected;
            assert!(
                difference.abs() <= TOLERANCE,
                "tint {tint:?} rendered as {rendered:?}: channel {channel} \
                 expected about {expected}"
            );
        }
    }
}
