//! End-to-end GPU color fidelity tests for the deviation heatmap.

#![allow(clippy::expect_used)]

mod common;

use common::{
    camera_looking_at_origin, dark_thumbnail_spec, gpu_test_lock, identity_uniform,
    test_render_deadline, DARK_TEST_BACKGROUND,
};
use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, Vertex};
use occluview_render::{GpuMeshUniform, Offscreen};

/// A shallow dome in one uniform color; the curvature makes the shading vary.
fn colored_dome_mesh(color: [u8; 4]) -> Mesh {
    const RING: usize = 12;
    let mut builder = MeshBuilder::new();
    let apex = builder.push_vertex(
        Vertex::at(Vec3::new(0.0, 0.0, 0.45))
            .with_normal(Vec3::Z)
            .with_color(color),
    );
    let rim: Vec<u32> = (0..RING)
        .map(|step| {
            #[allow(clippy::cast_precision_loss)]
            let angle = std::f32::consts::TAU * step as f32 / RING as f32;
            let position = Vec3::new(0.6 * angle.cos(), 0.6 * angle.sin(), 0.0);
            builder.push_vertex(
                Vertex::at(position)
                    .with_normal((position + Vec3::Z * 0.35).normalize())
                    .with_color(color),
            )
        })
        .collect();
    for step in 0..RING {
        builder.push_triangle(apex, rim[step], rim[(step + 1) % RING]);
    }
    builder.build().expect("valid dome mesh")
}

/// A dome whose rim sweeps a color ramp.
fn ramped_dome_mesh(stops: &[[u8; 4]]) -> Mesh {
    const RING: usize = 24;
    let mut builder = MeshBuilder::new();
    let colour_at_slot = |slot: usize| -> [u8; 4] { stops[slot * stops.len() / RING.max(1)] };
    let apex = builder.push_vertex(
        Vertex::at(Vec3::new(0.0, 0.0, 0.45))
            .with_normal(Vec3::Z)
            .with_color(colour_at_slot(RING / 2)),
    );
    let rim: Vec<u32> = (0..RING)
        .map(|step| {
            #[allow(clippy::cast_precision_loss)]
            let angle = std::f32::consts::TAU * step as f32 / RING as f32;
            let position = Vec3::new(0.6 * angle.cos(), 0.6 * angle.sin(), 0.0);
            builder.push_vertex(
                Vertex::at(position)
                    .with_normal((position + Vec3::Z * 0.35).normalize())
                    .with_color(colour_at_slot(step)),
            )
        })
        .collect();
    for step in 0..RING {
        builder.push_triangle(apex, rim[step], rim[(step + 1) % RING]);
    }
    builder.build().expect("valid ramped dome mesh")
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

/// Deviation ramp endpoints copied from `occluview-align`'s `MAGNITUDE_RAMP`; the crates stay independent.
const DEVIATION_ZERO: [u8; 4] = [49, 111, 216, 255];
const DEVIATION_MAX: [u8; 4] = [222, 77, 57, 255];

/// Uploaded colors reach the screen unchanged apart from one uniform shade factor.
#[test]
fn a_measured_map_reaches_the_screen_in_the_colour_it_was_uploaded_in() {
    let _gpu = gpu_test_lock();
    for uploaded in [DEVIATION_ZERO, DEVIATION_MAX, [24, 200, 64, 255]] {
        let pixels = render_measured_dome(&colored_dome_mesh(uploaded));
        let mut covered = 0usize;
        for px in pixels.as_chunks::<4>().0 {
            // A single-sample target leaves background at the clear color.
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
            // Shader clamp 0.96..=1.05: lower bound less one 8-bit level, upper
            // plus one level and 0.01.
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
fn a_measured_map_keeps_its_hue_and_its_shading() {
    let _gpu = gpu_test_lock();
    let color = [24u8, 200, 64, 255];
    let mesh = colored_dome_mesh(color);
    let cam = camera_looking_at_origin();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");

    let render = |measured_map: u32| {
        let uniform = GpuMeshUniform {
            measured_map,
            ..identity_uniform([1.0, 1.0, 1.0, 1.0], 1.0)
        };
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

    let map_pixels = render(1);
    let lit_pixels = render(0);

    let background = DARK_TEST_BACKGROUND;
    let is_background = |px: &[u8]| {
        (f64::from(px[0]) / 255.0 - background[0]).abs() < 0.02
            && (f64::from(px[1]) / 255.0 - background[1]).abs() < 0.02
    };

    let mut covered = 0usize;
    let mut brightest = 0u8;
    let mut darkest = 255u8;
    for px in map_pixels.as_chunks::<4>().0 {
        if is_background(px) {
            continue;
        }
        covered += 1;
        // Shading scales channels equally, so the hue ordering must survive.
        assert!(
            px[1] > px[2] && px[2] > px[0],
            "the measured hue did not survive: {px:?}"
        );
        brightest = brightest.max(px[1]);
        darkest = darkest.min(px[1]);
    }
    assert!(covered > 50, "the mapped triangle rendered almost nothing");
    assert!(
        brightest.saturating_sub(darkest) > 8,
        "a measured map must still be shaded: the surface came out flat \
         ({darkest}..{brightest}), an unreadable blob"
    );

    let differs_from_plain_lit = lit_pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(map_pixels.as_chunks::<4>().0.iter())
        .any(|(lit, mapped)| !is_background(mapped) && lit[..3] != mapped[..3]);
    assert!(
        differs_from_plain_lit,
        "the mapped pass must differ from the ordinary lit one, or this proves nothing"
    );
}
