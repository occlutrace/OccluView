//! Texture sampling tests for the offscreen renderer.

#![allow(clippy::expect_used)]

mod common;

use common::{
    camera_looking_at_origin, dark_thumbnail_spec, gpu_test_lock, test_render_deadline,
};
use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, MeshTexture, Vertex};
use occluview_render::{GpuMeshUniform, GpuTexture, Offscreen};

/// A triangle whose UVs span the unit square, run through the full texture
/// path (UV -> WGSL sampler -> tint -> lighting) against a synthetic 2x2
/// checkerboard so the golden output stays deterministic.
fn textured_triangle_mesh() -> Mesh {
    // UV-mapped triangle covering UV space [0,0]-[1,1].
    let mut b = MeshBuilder::new();
    let a = b.push_vertex(
        Vertex::at(Vec3::new(-0.5, -0.5, 0.0))
            .with_normal(Vec3::Z)
            .with_uv([0.0, 0.0]),
    );
    let c = b.push_vertex(
        Vertex::at(Vec3::new(0.5, -0.5, 0.0))
            .with_normal(Vec3::Z)
            .with_uv([1.0, 0.0]),
    );
    let d = b.push_vertex(
        Vertex::at(Vec3::new(0.0, 0.5, 0.0))
            .with_normal(Vec3::Z)
            .with_uv([0.5, 1.0]),
    );
    b.push_triangle(a, c, d);
    b.build().expect("valid textured mesh")
}

/// A 2x2 checkerboard: top-left + bottom-right red, other two green.
fn checkerboard_texture() -> MeshTexture {
    MeshTexture::new(
        2,
        2,
        vec![
            255, 0, 0, 255, // (0,0) red
            0, 255, 0, 255, // (1,0) green
            0, 255, 0, 255, // (0,1) green
            255, 0, 0, 255, // (1,1) red
        ],
    )
}

#[test]
fn textured_triangle_renders_checkerboard() {
    let _gpu = gpu_test_lock();
    let mesh = textured_triangle_mesh();
    let cam = camera_looking_at_origin();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let device = offscreen.renderer().device();
    let queue = offscreen.renderer().queue();

    let gpu_tex = GpuTexture::upload(offscreen.renderer(), device, queue, &checkerboard_texture());

    let uniform = GpuMeshUniform {
        model: [
            1.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        ],
        tint: [1.0, 1.0, 1.0, 1.0],
        opacity: 1.0,
        has_texture: 1,
        show_orientation: 0,
        show_vertex_colors: 1,
        show_texture: 1,
        measured_map: 0,
        ..GpuMeshUniform::identity()
    };

    let entries = [occluview_render::SceneDrawEntry {
        mesh: &mesh,
        uniform: &uniform,
        texture: Some(&gpu_tex),
    }];
    let spec = dark_thumbnail_spec();
    let pixels = pollster::block_on(offscreen.render_scene_with_deadline(
        &entries,
        &cam,
        spec,
        test_render_deadline(),
    ))
    .expect("render scene");

    // Both checker colours must be sampled, not a flat tint.
    let bg = [10, 10, 10, 255];
    let mut non_bg = 0usize;
    let mut red_dominant = 0usize;
    let mut green_dominant = 0usize;
    for px in pixels.as_chunks::<4>().0 {
        if px[0] == bg[0] && px[1] == bg[1] && px[2] == bg[2] {
            continue;
        }
        non_bg += 1;
        let (r, g) = (i32::from(px[0]), i32::from(px[1]));
        if r > g + 20 {
            red_dominant += 1;
        } else if g > r + 20 {
            green_dominant += 1;
        }
    }
    assert!(non_bg > 50, "textured triangle rendered almost nothing");
    assert!(
        red_dominant > 5 && green_dominant > 5,
        "checkerboard not visible: red={red_dominant} green={green_dominant} \
         (expected both > 5 — texture sampling may be broken)"
    );
}
