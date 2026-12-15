//! Ghost cut view: with the clip enabled the kept side stays within 6 luma of
//! the hard clip and the cut-away side is faint; with the plane disabled the
//! ghost path renders bit-identically to the plain viewport.

// Test-only casts, expect calls, short vertex names and six-argument probes.
#![allow(
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::too_many_arguments
)]

mod common;

use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, MeshTexture, Vertex};
use occluview_render::{
    ClipPlane, GpuCamera, GpuMeshUniform, Offscreen, PreparedScene, PreparedSceneClipRequest,
    PreparedSceneSource, PreparedViewportClipRequest, ThumbnailSpec, ViewportSpec,
};

use common::{gpu_test_lock, identity_uniform, test_render_deadline};

const SIZE: u16 = 128;
const DARK_BG: [f64; 4] = [0.04, 0.04, 0.04, 1.0];

/// A warm off-white UV sphere, so the ghost's desaturation is visible.
fn uv_sphere(radius: f32, stacks: usize, slices: usize) -> Mesh {
    let mut b = MeshBuilder::new();
    let color = [214, 202, 188, 255];
    let mut grid = vec![vec![0u32; slices + 1]; stacks + 1];
    for (i, row) in grid.iter_mut().enumerate() {
        let phi = (i as f32 / stacks as f32) * std::f32::consts::PI;
        for (j, cell) in row.iter_mut().enumerate() {
            let theta = (j as f32 / slices as f32) * std::f32::consts::TAU;
            let n = Vec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin());
            *cell = b.push_vertex(Vertex::at(n * radius).with_normal(n).with_color(color));
        }
    }
    for i in 0..stacks {
        for j in 0..slices {
            let a = grid[i][j];
            let c = grid[i + 1][j];
            let d = grid[i][j + 1];
            let e = grid[i + 1][j + 1];
            b.push_triangle(a, c, d);
            b.push_triangle(d, c, e);
        }
    }
    b.build().expect("valid sphere mesh")
}

/// A UV sphere with white vertex color, so only the texture colors it.
fn uv_sphere_textured(radius: f32, stacks: usize, slices: usize) -> Mesh {
    let mut b = MeshBuilder::new();
    let white = [255, 255, 255, 255];
    let mut grid = vec![vec![0u32; slices + 1]; stacks + 1];
    for (i, row) in grid.iter_mut().enumerate() {
        let phi = (i as f32 / stacks as f32) * std::f32::consts::PI;
        for (j, cell) in row.iter_mut().enumerate() {
            let theta = (j as f32 / slices as f32) * std::f32::consts::TAU;
            let n = Vec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin());
            *cell = b.push_vertex(
                Vertex::at(n * radius)
                    .with_normal(n)
                    .with_color(white)
                    .with_uv([j as f32 / slices as f32, i as f32 / stacks as f32]),
            );
        }
    }
    for i in 0..stacks {
        for j in 0..slices {
            let a = grid[i][j];
            let c = grid[i + 1][j];
            let d = grid[i][j + 1];
            let e = grid[i + 1][j + 1];
            b.push_triangle(a, c, d);
            b.push_triangle(d, c, e);
        }
    }
    b.build().expect("valid textured sphere mesh")
}

fn solid_texture(rgba: [u8; 4]) -> MeshTexture {
    MeshTexture::new(2, 2, rgba.repeat(4))
}

fn textured_uniform() -> GpuMeshUniform {
    GpuMeshUniform {
        has_texture: 1,
        ..identity_uniform([1.0, 1.0, 1.0, 1.0], 1.0)
    }
}

fn camera(eye_z: f32) -> GpuCamera {
    let eye = Vec3::new(0.0, 0.0, eye_z);
    let view = glam::camera::rh::view::look_at_mat4(eye, Vec3::ZERO, Vec3::Y);
    let proj = glam::camera::rh::proj::directx::perspective(45.0_f32.to_radians(), 1.0, 0.1, 100.0);
    GpuCamera::new(view, proj, Vec3::new(-0.3, 0.4, 1.0).normalize(), eye)
}

fn prepared(offscreen: &Offscreen, mesh: &Mesh, uniform: GpuMeshUniform) -> PreparedScene {
    offscreen.prepare_scene(&[PreparedSceneSource {
        mesh,
        uniform,
        visible: true,
        wireframe: false,
        contact: None,
    }])
}

fn render_disabled_clip_ghost_path(
    offscreen: &Offscreen,
    scene: &PreparedScene,
    camera: &GpuCamera,
    spec: ViewportSpec,
) -> Vec<u8> {
    let disabled = ClipPlane::disabled();
    pollster::block_on(
        offscreen.render_prepared_viewport_with_clip_and_overlay_with_deadline(
            PreparedViewportClipRequest {
                scene,
                overlay: None,
                camera,
                clip: &disabled,
                spec,
                show_ghost: true,
                deadline: test_render_deadline(),
            },
        ),
    )
    .expect("ghost-path render")
}

/// Mean per-channel color (0..255) of a normalized rectangular patch.
/// Panics when the normalized patch is empty.
fn region_mean_rgb(pixels: &[u8], size: u16, x0: f32, x1: f32, y0: f32, y1: f32) -> [f32; 3] {
    let size = usize::from(size);
    let (xa, xb) = ((x0 * size as f32) as usize, (x1 * size as f32) as usize);
    let (ya, yb) = ((y0 * size as f32) as usize, (y1 * size as f32) as usize);
    let mut sum = [0u64; 3];
    let mut count = 0u64;
    for y in ya..yb {
        for x in xa..xb {
            let i = (y * size + x) * 4;
            sum[0] += u64::from(pixels[i]);
            sum[1] += u64::from(pixels[i + 1]);
            sum[2] += u64::from(pixels[i + 2]);
            count += 1;
        }
    }
    assert!(count > 0, "empty pixel patch: x {xa}..{xb}, y {ya}..{yb}");
    [
        sum[0] as f32 / count as f32,
        sum[1] as f32 / count as f32,
        sum[2] as f32 / count as f32,
    ]
}

/// Mean luma (0..765) of a normalized rectangular patch of an RGBA8 image.
/// Panics when the normalized patch is empty.
fn region_mean_luma(pixels: &[u8], size: u16, x0: f32, x1: f32, y0: f32, y1: f32) -> f32 {
    let size = usize::from(size);
    let (xa, xb) = ((x0 * size as f32) as usize, (x1 * size as f32) as usize);
    let (ya, yb) = ((y0 * size as f32) as usize, (y1 * size as f32) as usize);
    let mut sum = 0u64;
    let mut count = 0u64;
    for y in ya..yb {
        for x in xa..xb {
            let i = (y * size + x) * 4;
            sum += u64::from(pixels[i]) + u64::from(pixels[i + 1]) + u64::from(pixels[i + 2]);
            count += 1;
        }
    }
    assert!(count > 0, "empty pixel patch: x {xa}..{xb}, y {ya}..{yb}");
    sum as f32 / count as f32
}

#[test]
fn ghost_cut_view_fades_removed_side() {
    let _gpu = gpu_test_lock();
    let mesh = uv_sphere(1.0, 48, 64);
    let cam = camera(4.0);
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let scene = prepared(&offscreen, &mesh, identity_uniform([1.0, 1.0, 1.0, 1.0], 1.0));

    // Vertical cut keeps x >= 0 opaque and ghosts x < 0.
    let clip = ClipPlane::new([1.0, 0.0, 0.0], 0.0);

    let ghost = pollster::block_on(
        offscreen.render_prepared_viewport_with_clip_and_overlay_with_deadline(
            PreparedViewportClipRequest {
                scene: &scene,
                overlay: None,
                camera: &cam,
                clip: &clip,
                spec: ViewportSpec {
                    size_px: [SIZE, SIZE],
                    background: DARK_BG,
                },
                show_ghost: true,
                deadline: test_render_deadline(),
            },
        ),
    )
    .expect("ghost render");

    let hard = pollster::block_on(offscreen.render_prepared_scene_with_clip_with_deadline(
        PreparedSceneClipRequest {
            scene: &scene,
            camera: &cam,
            clip: &clip,
            spec: ThumbnailSpec {
                size_px: SIZE,
                background: DARK_BG,
            },
            deadline: test_render_deadline(),
        },
    ))
    .expect("hard-clip render");

    // Left third is cut away, right third kept.
    let cutaway_ghost = region_mean_luma(&ghost, SIZE, 0.22, 0.40, 0.40, 0.60);
    let cutaway_hard = region_mean_luma(&hard, SIZE, 0.22, 0.40, 0.40, 0.60);
    let kept_ghost = region_mean_luma(&ghost, SIZE, 0.60, 0.78, 0.40, 0.60);
    let kept_hard = region_mean_luma(&hard, SIZE, 0.60, 0.78, 0.40, 0.60);
    let background = region_mean_luma(&ghost, SIZE, 0.02, 0.12, 0.02, 0.12);

    assert!(
        (kept_ghost - kept_hard).abs() < 6.0,
        "kept side changed with ghost pass: ghost={kept_ghost} hard={kept_hard}"
    );
    assert!(
        kept_ghost > background + 120.0,
        "kept side not solid: kept={kept_ghost} bg={background}"
    );
    assert!(
        cutaway_hard < background + 12.0,
        "hard clip left geometry on the removed side: cutaway={cutaway_hard} bg={background}"
    );
    // The ghosted side sits between the background and the opaque side.
    assert!(
        cutaway_ghost > cutaway_hard + 10.0,
        "ghost did not fill the removed side: ghost={cutaway_ghost} hard={cutaway_hard}"
    );
    assert!(
        cutaway_ghost + 40.0 < kept_ghost,
        "ghost side not clearly fainter than kept side: ghost={cutaway_ghost} kept={kept_ghost}"
    );
}

#[test]
fn disabled_clip_skips_ghost_and_matches_plain_render() {
    let _gpu = gpu_test_lock();
    let mesh = uv_sphere(1.0, 32, 48);
    let cam = camera(4.0);
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let scene = prepared(&offscreen, &mesh, identity_uniform([1.0, 1.0, 1.0, 1.0], 1.0));
    let spec = ViewportSpec {
        size_px: [SIZE, SIZE],
        background: DARK_BG,
    };

    let ghost_path = render_disabled_clip_ghost_path(&offscreen, &scene, &cam, spec);
    let plain = pollster::block_on(offscreen.render_prepared_viewport_with_deadline(
        &scene,
        &cam,
        spec,
        test_render_deadline(),
    ))
    .expect("plain render");

    assert_eq!(
        ghost_path, plain,
        "disabled clip must render identically with and without the ghost path"
    );
}

#[test]
fn ghost_setting_off_hides_the_removed_side() {
    let _gpu = gpu_test_lock();
    let mesh = uv_sphere(1.0, 32, 48);
    let cam = camera(4.0);
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let scene = prepared(&offscreen, &mesh, identity_uniform([1.0, 1.0, 1.0, 1.0], 1.0));
    let clip = ClipPlane::new([1.0, 0.0, 0.0], 0.0);
    let spec = ViewportSpec {
        size_px: [SIZE, SIZE],
        background: DARK_BG,
    };
    let render = |show_ghost: bool| {
        pollster::block_on(
            offscreen.render_prepared_viewport_with_clip_and_overlay_with_deadline(
                PreparedViewportClipRequest {
                    scene: &scene,
                    overlay: None,
                    camera: &cam,
                    clip: &clip,
                    spec,
                    show_ghost,
                    deadline: test_render_deadline(),
                },
            ),
        )
        .expect("clipped prepared viewport render")
    };
    let without_ghost = render(false);
    let with_ghost = render(true);
    let cutaway = region_mean_luma(&without_ghost, SIZE, 0.22, 0.40, 0.40, 0.60);
    let background = region_mean_luma(&without_ghost, SIZE, 0.02, 0.12, 0.02, 0.12);
    let ghosted = region_mean_luma(&with_ghost, SIZE, 0.22, 0.40, 0.40, 0.60);

    assert!(
        cutaway < background + 12.0,
        "show_ghost false left geometry on the removed side: cutaway={cutaway} bg={background}"
    );
    assert!(
        ghosted > cutaway + 10.0,
        "show_ghost true did not draw the removed side: ghost={ghosted} off={cutaway}"
    );
}

#[test]
fn clipped_prepared_viewport_draws_selection_overlay() {
    let _gpu = gpu_test_lock();
    let mesh = uv_sphere(1.0, 16, 24);
    let cam = camera(4.0);
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let base = prepared(&offscreen, &mesh, identity_uniform([1.0, 1.0, 1.0, 1.0], 1.0));
    let overlay = prepared(&offscreen, &mesh, identity_uniform([1.0, 0.0, 0.0, 1.0], 0.5));
    let clip = ClipPlane::new([1.0, 0.0, 0.0], 0.0);
    let spec = ViewportSpec {
        size_px: [SIZE, SIZE],
        background: DARK_BG,
    };
    let render = |overlay: Option<&PreparedScene>| {
        pollster::block_on(
            offscreen.render_prepared_viewport_with_clip_and_overlay_with_deadline(
                PreparedViewportClipRequest {
                    scene: &base,
                    overlay,
                    camera: &cam,
                    clip: &clip,
                    spec,
                    show_ghost: false,
                    deadline: test_render_deadline(),
                },
            ),
        )
        .expect("clipped prepared viewport render")
    };

    let base_pixels = render(None);
    let overlay_pixels = render(Some(&overlay));

    assert_ne!(
        base_pixels, overlay_pixels,
        "an overlay passed to the clipped viewport render must change the output"
    );
}

#[test]
fn textured_ghost_tracks_texture_not_flat_shell() {
    let _gpu = gpu_test_lock();
    let mesh = uv_sphere_textured(1.0, 48, 64);
    let cam = camera(4.0);
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let spec = ViewportSpec {
        size_px: [SIZE, SIZE],
        background: DARK_BG,
    };
    let clip = ClipPlane::new([1.0, 0.0, 0.0], 0.0);

    let render = |rgba: [u8; 4]| {
        let mut m = mesh.clone();
        m.set_texture(solid_texture(rgba));
        let scene = prepared(&offscreen, &m, textured_uniform());
        pollster::block_on(
            offscreen.render_prepared_viewport_with_clip_and_overlay_with_deadline(
                PreparedViewportClipRequest {
                    scene: &scene,
                    overlay: None,
                    camera: &cam,
                    clip: &clip,
                    spec,
                    show_ghost: true,
                    deadline: test_render_deadline(),
                },
            ),
        )
        .expect("textured ghost render")
    };

    let dark = render([28, 20, 18, 255]);
    let light = render([232, 236, 242, 255]);

    let ghost_dark = region_mean_rgb(&dark, SIZE, 0.22, 0.40, 0.40, 0.60);
    let ghost_light = region_mean_rgb(&light, SIZE, 0.22, 0.40, 0.40, 0.60);
    let ghost_dark_luma = ghost_dark[0] + ghost_dark[1] + ghost_dark[2];
    let ghost_light_luma = ghost_light[0] + ghost_light[1] + ghost_light[2];

    assert!(
        ghost_light_luma > ghost_dark_luma + 40.0,
        "textured ghost ignores the texture (flat shell): light={ghost_light_luma} dark={ghost_dark_luma}"
    );
    let kept_dark = region_mean_rgb(&dark, SIZE, 0.60, 0.78, 0.40, 0.60);
    let kept_light = region_mean_rgb(&light, SIZE, 0.60, 0.78, 0.40, 0.60);
    let kept_dark_luma = kept_dark[0] + kept_dark[1] + kept_dark[2];
    let kept_light_luma = kept_light[0] + kept_light[1] + kept_light[2];
    assert!(
        kept_light_luma > kept_dark_luma + 60.0,
        "kept side should track the texture: light={kept_light_luma} dark={kept_dark_luma}"
    );
}

#[test]
fn textured_cut_keeps_kept_side_identical() {
    let _gpu = gpu_test_lock();
    let mut mesh = uv_sphere_textured(1.0, 48, 64);
    mesh.set_texture(solid_texture([210, 176, 150, 255]));
    let cam = camera(4.0);
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let scene = prepared(&offscreen, &mesh, textured_uniform());
    let clip = ClipPlane::new([1.0, 0.0, 0.0], 0.0);

    let ghost = pollster::block_on(
        offscreen.render_prepared_viewport_with_clip_and_overlay_with_deadline(
            PreparedViewportClipRequest {
                scene: &scene,
                overlay: None,
                camera: &cam,
                clip: &clip,
                spec: ViewportSpec {
                    size_px: [SIZE, SIZE],
                    background: DARK_BG,
                },
                show_ghost: true,
                deadline: test_render_deadline(),
            },
        ),
    )
    .expect("ghost render");
    let hard = pollster::block_on(offscreen.render_prepared_scene_with_clip_with_deadline(
        PreparedSceneClipRequest {
            scene: &scene,
            camera: &cam,
            clip: &clip,
            spec: ThumbnailSpec {
                size_px: SIZE,
                background: DARK_BG,
            },
            deadline: test_render_deadline(),
        },
    ))
    .expect("hard-clip render");

    let kept_ghost = region_mean_luma(&ghost, SIZE, 0.60, 0.78, 0.40, 0.60);
    let kept_hard = region_mean_luma(&hard, SIZE, 0.60, 0.78, 0.40, 0.60);
    let background = region_mean_luma(&ghost, SIZE, 0.02, 0.12, 0.02, 0.12);
    assert!(
        (kept_ghost - kept_hard).abs() < 6.0,
        "textured kept side changed with ghost pass: ghost={kept_ghost} hard={kept_hard}"
    );
    assert!(
        kept_ghost > background + 100.0,
        "textured kept side not solid: kept={kept_ghost} bg={background}"
    );
}

#[test]
fn disabled_clip_on_textured_matches_plain() {
    let _gpu = gpu_test_lock();
    let mut mesh = uv_sphere_textured(1.0, 32, 48);
    mesh.set_texture(solid_texture([214, 176, 150, 255]));
    let cam = camera(4.0);
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let scene = prepared(&offscreen, &mesh, textured_uniform());
    let spec = ViewportSpec {
        size_px: [SIZE, SIZE],
        background: DARK_BG,
    };

    let ghost_path = render_disabled_clip_ghost_path(&offscreen, &scene, &cam, spec);
    let plain = pollster::block_on(offscreen.render_prepared_viewport_with_deadline(
        &scene,
        &cam,
        spec,
        test_render_deadline(),
    ))
    .expect("plain render");

    assert_eq!(
        ghost_path, plain,
        "disabled clip on a textured mesh must render identically with the ghost path"
    );
}

#[test]
#[should_panic(expected = "empty pixel patch")]
fn region_mean_luma_rejects_an_empty_patch() {
    let pixels = vec![0u8; 4 * 8 * 8];
    let _ = region_mean_luma(&pixels, 8, 0.5, 0.5, 0.0, 1.0);
}

#[test]
#[should_panic(expected = "empty pixel patch")]
fn region_mean_rgb_rejects_an_empty_patch() {
    let pixels = vec![0u8; 4 * 8 * 8];
    let _ = region_mean_rgb(&pixels, 8, 0.0, 1.0, 0.5, 0.5);
}
