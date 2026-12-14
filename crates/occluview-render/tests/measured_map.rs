//! End-to-end GPU color fidelity tests for the measured deviation map.
//!
//! The ramp colors are fixtures copied from `occluview-align`; the deviation-to-color
//! mapping itself is covered in that crate, not here.

#![allow(clippy::expect_used)]

mod common;

use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, Vertex};
use occluview_render::{GpuCamera, GpuMeshUniform, Offscreen, RenderDeadline, ThumbnailSpec};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;

const SIZE: u16 = 64;
const DARK_TEST_BACKGROUND: [f64; 4] = [0.039, 0.039, 0.039, 1.0];

fn gpu_test_lock() -> MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    common::ensure_test_runtime_dir();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .expect("measured-map GPU test lock is not poisoned")
}

fn test_render_deadline() -> RenderDeadline {
    RenderDeadline::after(Duration::from_secs(5))
}

fn dark_thumbnail_spec() -> ThumbnailSpec {
    ThumbnailSpec {
        size_px: SIZE,
        background: DARK_TEST_BACKGROUND,
    }
}

fn camera_looking_at_origin() -> GpuCamera {
    let view = glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 0.0, 2.0), Vec3::ZERO, Vec3::Y);
    let proj = glam::camera::rh::proj::directx::perspective(45.0_f32.to_radians(), 1.0, 0.1, 100.0);
    GpuCamera::new(
        view,
        proj,
        Vec3::new(0.0, 0.0, 1.0),
        Vec3::new(0.0, 0.0, 2.0),
    )
}

fn identity_uniform(tint: [f32; 4], opacity: f32) -> GpuMeshUniform {
    GpuMeshUniform {
        model: [
            1.0, 0.0, 0.0, 0.0,
            0.0, 1.0, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            0.0, 0.0, 0.0, 1.0,
        ],
        tint,
        opacity,
        has_texture: 0,
        show_orientation: 0,
        show_vertex_colors: 1,
        show_texture: 1,
        measured_map: 0,
        ..GpuMeshUniform::identity()
    }
}

fn dome_mesh(ring: usize, color_at: impl Fn(usize) -> [u8; 4]) -> Mesh {
    let mut builder = MeshBuilder::new();
    let apex = builder.push_vertex(
        Vertex::at(Vec3::new(0.0, 0.0, 0.45))
            .with_normal(Vec3::Z)
            .with_color(color_at(ring / 2)),
    );
    let rim: Vec<u32> = (0..ring)
        .map(|step| {
            #[allow(clippy::cast_precision_loss)]
            let angle = std::f32::consts::TAU * step as f32 / ring as f32;
            let position = Vec3::new(0.6 * angle.cos(), 0.6 * angle.sin(), 0.0);
            builder.push_vertex(
                Vertex::at(position)
                    .with_normal((position + Vec3::Z * 0.35).normalize())
                    .with_color(color_at(step)),
            )
        })
        .collect();
    for step in 0..ring {
        builder.push_triangle(apex, rim[step], rim[(step + 1) % ring]);
    }
    builder.build().expect("valid dome mesh")
}

/// A shallow dome in one uniform color; the curvature makes the shading vary.
fn colored_dome_mesh(color: [u8; 4]) -> Mesh {
    dome_mesh(12, |_| color)
}

/// A dome whose rim sweeps a color ramp.
fn ramped_dome_mesh(stops: &[[u8; 4]]) -> Mesh {
    const RING: usize = 24;
    dome_mesh(RING, |slot| stops[slot * stops.len() / RING.max(1)])
}

/// A full-frame quad on the XY plane with a `+Z` normal.
fn full_frame_quad_mesh(color: [u8; 4]) -> Mesh {
    let mut builder = MeshBuilder::new();
    let corners = [
        Vec3::new(-2.0, -2.0, 0.0),
        Vec3::new(2.0, -2.0, 0.0),
        Vec3::new(2.0, 2.0, 0.0),
        Vec3::new(-2.0, 2.0, 0.0),
    ]
    .map(|position| {
        builder.push_vertex(Vertex::at(position).with_normal(Vec3::Z).with_color(color))
    });
    builder.push_triangle(corners[0], corners[1], corners[2]);
    builder.push_triangle(corners[0], corners[2], corners[3]);
    builder.build().expect("valid quad mesh")
}

fn render_measured_dome(mesh: &Mesh) -> Vec<u8> {
    let cam = camera_looking_at_origin();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let uniform = GpuMeshUniform {
        measured_map: 1,
        // A measured map must ignore the default scan tint.
        ..identity_uniform([0.98, 0.90, 0.80, 1.0], 1.0)
    };
    let entries = [occluview_render::SceneDrawEntry {
        mesh,
        uniform: &uniform,
        texture: None,
    }];
    pollster::block_on(offscreen.render_scene_with_deadline(
        &entries,
        &cam,
        dark_thumbnail_spec(),
        test_render_deadline(),
    ))
    .expect("render scene")
}

/// Deviation ramp endpoints; they mirror `occluview-align`, unchecked.
const DEVIATION_ZERO: [u8; 4] = [49, 111, 216, 255];
const DEVIATION_MAX: [u8; 4] = [222, 77, 57, 255];

/// Uploaded colours reach the screen unchanged apart from one uniform shade factor.
#[test]
fn a_measured_map_reaches_the_screen_in_the_colour_it_was_uploaded_in() {
    let _gpu = gpu_test_lock();
    for uploaded in [DEVIATION_ZERO, DEVIATION_MAX, [24, 200, 64, 255]] {
        let pixels = render_measured_dome(&colored_dome_mesh(uploaded));
        let mut covered = 0usize;
        for px in pixels.as_chunks::<4>().0 {
            // A single-sample target leaves background at the clear colour.
            if px[0].abs_diff(10) <= 1 && px[1].abs_diff(10) <= 1 && px[2].abs_diff(10) <= 1 {
                continue;
            }
            covered += 1;
            // One shade factor must explain all three channels.
            let (slot, brightest) = (0..3)
                .map(|slot| (slot, uploaded[slot]))
                .max_by_key(|(_, value)| *value)
                .expect("a brightest channel");
            let shade = f64::from(px[slot]) / f64::from(brightest);
            // Shade stays within 0.96..=1.05, plus one 8-bit step of the brightest channel.
            let step = 1.0 / f64::from(brightest);
            assert!(
                (0.96 - step..=1.06 + step).contains(&shade),
                "pixel {px:?} is not {uploaded:?} under any legal shading (factor {shade:.3})"
            );
            for channel in 0..3 {
                let expected = f64::from(uploaded[channel]) * shade;
                assert!(
                    (expected - f64::from(px[channel])).abs() <= 4.0,
                    "channel {channel} of {px:?} is not {uploaded:?} shaded by {shade:.3} — \
                     the renderer changed the measured colour"
                );
            }
        }
        assert!(covered > 50, "the mapped dome rendered almost nothing");
    }
}

/// A swept deviation keeps its transition on screen.
#[test]
fn a_swept_deviation_arrives_on_screen_as_a_transition() {
    let _gpu = gpu_test_lock();
    let stops = [
        DEVIATION_ZERO,
        [88, 204, 229, 255],
        [109, 226, 108, 255],
        [233, 205, 91, 255],
        DEVIATION_MAX,
    ];
    let pixels = render_measured_dome(&ramped_dome_mesh(&stops));

    let (mut cold, mut nominal, mut hot) = (0usize, 0usize, 0usize);
    for px in pixels.as_chunks::<4>().0 {
        if px[0].abs_diff(10) <= 1 && px[1].abs_diff(10) <= 1 && px[2].abs_diff(10) <= 1 {
            continue;
        }
        if px[2] > px[0] && px[2] > px[1] {
            cold += 1;
        } else if px[1] > px[0] && px[1] > px[2] {
            nominal += 1;
        } else if px[0] > px[1] && px[0] > px[2] {
            hot += 1;
        }
    }
    for (name, count) in [("cold", cold), ("nominal", nominal), ("hot", hot)] {
        assert!(
            count > 10,
            "only {count} {name} pixels reached the screen — the map came out flat \
             ({cold} cold, {nominal} nominal, {hot} hot)"
        );
    }
}

#[test]
fn a_measured_map_has_visible_scalar_form_and_gloss_contrast() {
    let _gpu = gpu_test_lock();
    let uploaded = [120, 180, 40, 255];
    let pixels = render_measured_dome(&colored_dome_mesh(uploaded));
    let brightest = f64::from(uploaded[1]);
    let mut minimum: f64 = 1.1;
    let mut maximum: f64 = 0.0;
    for px in pixels.as_chunks::<4>().0 {
        if px[0].abs_diff(10) <= 1 && px[1].abs_diff(10) <= 1 && px[2].abs_diff(10) <= 1 {
            continue;
        }
        let shade = f64::from(px[1]) / brightest;
        minimum = minimum.min(shade);
        maximum = maximum.max(shade);
    }
    assert!(
        maximum - minimum >= 0.065,
        "the measured surface is too flat to show form/gloss: {minimum:.3}..{maximum:.3}"
    );
}

#[test]
fn render_scene_with_deadline_blends_a_translucent_entry() {
    let _gpu = gpu_test_lock();
    let cam = camera_looking_at_origin();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let mesh = colored_dome_mesh([255, 0, 0, 255]);
    let render = |opacity: f32| {
        let uniform = identity_uniform([1.0, 0.0, 0.0, 1.0], opacity);
        let entries = [occluview_render::SceneDrawEntry {
            mesh: &mesh,
            uniform: &uniform,
            texture: None,
        }];
        pollster::block_on(offscreen.render_scene_with_deadline(
            &entries,
            &cam,
            dark_thumbnail_spec(),
            test_render_deadline(),
        ))
        .expect("render scene")
    };
    let opaque = render(1.0);
    let translucent = render(0.5);
    let center = (usize::from(SIZE / 2) * usize::from(SIZE) + usize::from(SIZE / 2)) * 4;
    let opaque_center = &opaque[center..center + 4];
    let translucent_center = &translucent[center..center + 4];
    assert!(
        translucent_center[0] < opaque_center[0],
        "a half-opacity red entry rendered as {} against the opaque {}",
        translucent_center[0],
        opaque_center[0]
    );
    assert_eq!(
        translucent_center[3],
        u8::MAX,
        "blending over an opaque background must leave alpha opaque"
    );
}

#[test]
fn blended_entry_listed_first_composites_over_an_opaque_entry() {
    let _gpu = gpu_test_lock();
    let cam = camera_looking_at_origin();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let opaque_mesh = full_frame_quad_mesh([0, 255, 0, 255]);
    let blended_mesh = full_frame_quad_mesh([255, 0, 0, 255]);
    let opaque_uniform = identity_uniform([1.0, 1.0, 1.0, 1.0], 1.0);
    let mut blended_uniform = identity_uniform([1.0, 1.0, 1.0, 1.0], 0.5);
    // Column-major model matrix: lift the blended quad 0.2 toward the camera.
    blended_uniform.model[14] = 0.2;
    let render = |entries: &[occluview_render::SceneDrawEntry<'_>]| {
        pollster::block_on(offscreen.render_scene_with_deadline(
            entries,
            &cam,
            dark_thumbnail_spec(),
            test_render_deadline(),
        ))
        .expect("render scene")
    };
    let opaque_only = render(&[occluview_render::SceneDrawEntry {
        mesh: &opaque_mesh,
        uniform: &opaque_uniform,
        texture: None,
    }]);
    let combined = render(&[
        occluview_render::SceneDrawEntry {
            mesh: &blended_mesh,
            uniform: &blended_uniform,
            texture: None,
        },
        occluview_render::SceneDrawEntry {
            mesh: &opaque_mesh,
            uniform: &opaque_uniform,
            texture: None,
        },
    ]);
    let center = (usize::from(SIZE / 2) * usize::from(SIZE) + usize::from(SIZE / 2)) * 4;
    let opaque_red = i32::from(opaque_only[center]);
    let combined_red = i32::from(combined[center]);
    assert!(
        combined_red - opaque_red >= 40,
        "the blended entry listed first added {} over the opaque {} red channel",
        combined_red - opaque_red,
        opaque_red
    );
}
