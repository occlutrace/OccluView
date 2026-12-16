//! End-to-end GPU color fidelity tests for the measured deviation map. Ramp fixtures
//! are copied from `occluview-align`; the deviation-to-color mapping is tested there.

#![allow(
    clippy::expect_used,
    reason = "measured-map tests assert texel sampling and GPU setup"
)]

mod common;

use std::sync::MutexGuard;

use occluview_core::Mesh;
use occluview_render::{GpuMeshUniform, Offscreen, SceneDrawEntry};

use common::{
    camera_looking_at_origin, colored_dome_mesh, dark_thumbnail_spec, dome_mesh, identity_uniform,
    test_render_deadline,
};

fn gpu_test_lock() -> MutexGuard<'static, ()> {
    common::gpu_test_lock_for("measured-map GPU test lock is not poisoned")
}

fn ramped_dome_mesh(stops: &[[u8; 4]]) -> Mesh {
    const RING: usize = 24;
    dome_mesh(RING, |slot| stops[slot * stops.len() / RING.max(1)])
}

fn render_measured_dome(mesh: &Mesh) -> Vec<u8> {
    let cam = camera_looking_at_origin();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let uniform = GpuMeshUniform {
        measured_map: 1,
        // A measured map must ignore the layer tint.
        ..identity_uniform([0.98, 0.90, 0.80, 1.0], 1.0)
    };
    let entries = [SceneDrawEntry {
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

fn is_background(px: &[u8]) -> bool {
    px[0].abs_diff(10) <= 1 && px[1].abs_diff(10) <= 1 && px[2].abs_diff(10) <= 1
}

/// Deviation ramp endpoints; they mirror `occluview-align`, unchecked.
const DEVIATION_ZERO: [u8; 4] = [49, 111, 216, 255];

const DEVIATION_MAX: [u8; 4] = [222, 77, 57, 255];

#[test]
fn a_measured_map_reaches_the_screen_in_the_colour_it_was_uploaded_in() {
    let _gpu = gpu_test_lock();
    for uploaded in [DEVIATION_ZERO, DEVIATION_MAX, [24, 200, 64, 255]] {
        let pixels = render_measured_dome(&colored_dome_mesh(uploaded));
        let mut covered = 0usize;
        let (slot, brightest) = (0..3)
            .map(|slot| (slot, uploaded[slot]))
            .max_by_key(|(_, value)| *value)
            .expect("a brightest channel");
        let step = 1.0 / f64::from(brightest);
        for px in pixels.as_chunks::<4>().0 {
            if is_background(px) {
                continue;
            }
            covered += 1;
            let shade = f64::from(px[slot]) / f64::from(brightest);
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
        if is_background(px) {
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
        if is_background(px) {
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
