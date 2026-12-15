//! Texture sampling tests for the offscreen renderer.

#![allow(
    clippy::expect_used,
    reason = "texture-pipeline tests assert sampling and rendered pixels"
)]

mod common;

use occluview_core::MeshTexture;
use occluview_render::{GpuMeshUniform, GpuTexture, Offscreen, SceneDrawEntry};

use common::{
    camera_looking_at_origin, dark_thumbnail_spec, gpu_test_lock, identity_uniform,
    test_render_deadline, textured_triangle_mesh,
};

fn checkerboard_texture() -> MeshTexture {
    MeshTexture::new(
        2,
        2,
        vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 255, 0, 255, 255, 0, 0, 255,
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

#[test]
fn attached_checkerboard_is_ignored_when_texture_sampling_is_disabled() {
    let _gpu = gpu_test_lock();
    let mesh = textured_triangle_mesh();
    let cam = camera_looking_at_origin();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let gpu_tex = GpuTexture::upload(
        offscreen.renderer(),
        offscreen.renderer().device(),
        offscreen.renderer().queue(),
        &checkerboard_texture(),
    );

    for uniform in [
        GpuMeshUniform {
            has_texture: 1,
            show_texture: 0,
            ..GpuMeshUniform::identity()
        },
        GpuMeshUniform {
            has_texture: 0,
            show_texture: 1,
            ..GpuMeshUniform::identity()
        },
    ] {
        let entries = [SceneDrawEntry {
            mesh: &mesh,
            uniform: &uniform,
            texture: Some(&gpu_tex),
        }];
        let pixels = pollster::block_on(offscreen.render_scene_with_deadline(
            &entries,
            &cam,
            dark_thumbnail_spec(),
            test_render_deadline(),
        ))
        .expect("render scene");

        let mut non_bg = 0usize;
        let mut coloured = 0usize;
        for px in pixels.as_chunks::<4>().0 {
            if px[0] == 10 && px[1] == 10 && px[2] == 10 {
                continue;
            }
            non_bg += 1;
            let (r, g) = (i32::from(px[0]), i32::from(px[1]));
            if r > g + 20 || g > r + 20 {
                coloured += 1;
            }
        }
        assert!(non_bg > 50, "untextured triangle rendered almost nothing");
        assert_eq!(
            coloured, 0,
            "a disabled texture flag must not sample the attached checkerboard"
        );
    }
}
