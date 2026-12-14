//! Texture sampling tests for the offscreen renderer.

#![allow(clippy::expect_used)]

mod common;

use occluview_core::MeshTexture;
use occluview_render::{GpuMeshUniform, GpuTexture, Offscreen, SceneDrawEntry};

use common::{
    camera_looking_at_origin, dark_thumbnail_spec, gpu_test_lock, identity_uniform,
    test_render_deadline, textured_triangle_mesh,
};

/// A 2x2 checkerboard with two red and two green texels; the test does not depend
/// on which texel reaches which corner.
fn checkerboard_texture() -> MeshTexture {
    MeshTexture::new(
        2,
        2,
        vec![
            255, 0, 0, 255,
            0, 255, 0, 255,
            0, 255, 0, 255,
            255, 0, 0, 255,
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
        has_texture: 1,
        ..identity_uniform([1.0, 1.0, 1.0, 1.0], 1.0)
    };

    let entries = [SceneDrawEntry {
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

    // The dark test background clears to 10 in RGBA8.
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
