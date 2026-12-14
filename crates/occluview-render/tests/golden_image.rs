//! Golden-image and feature tests for the offscreen renderer.
//!
//! `golden_triangle_matches_baseline` allows fewer than 5 percent of pixels to
//! exceed `TOLERANCE`; regenerate the committed PNG with
//! `regenerate_golden_triangle`.

#![allow(clippy::expect_used)]

mod common;

use common::{
    camera_looking_at_origin, dark_thumbnail_spec, gpu_test_lock, identity_uniform,
    test_render_deadline, SIZE,
};
use occluview_core::test_support::render_triangle_mesh;
use occluview_render::{Offscreen, PreparedSceneSource, ThumbnailSpec, ViewportSpec};

const TOLERANCE: u8 = 8; // per-channel diff allowed
const TRANSPARENT_THUMBNAIL_BACKGROUND: [f64; 4] = [0.0, 0.0, 0.0, 0.0];

fn render_to_pixels() -> Vec<u8> {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let cam = camera_looking_at_origin();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    pollster::block_on(offscreen.render_with_deadline(
        &mesh,
        &cam,
        dark_thumbnail_spec(),
        test_render_deadline(),
    ))
    .expect("render")
}

fn pixel_at(pixels: &[u8], width: usize, x: usize, y: usize) -> &[u8] {
    let start = (y * width + x) * 4;
    &pixels[start..start + 4]
}

#[test]
fn default_thumbnail_background_is_transparent() {
    let spec = ThumbnailSpec::default();
    for (actual, expected) in spec
        .background
        .into_iter()
        .zip(TRANSPARENT_THUMBNAIL_BACKGROUND)
    {
        assert!((actual - expected).abs() < f64::EPSILON);
    }
}

/// Writes the committed triangle baseline.
#[test]
#[ignore = "regenerates the committed golden baseline; run only after an intentional shader change"]
fn regenerate_golden_triangle() {
    let pixels = render_to_pixels();
    let baseline_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/baselines");
    let baseline_path = format!("{baseline_dir}/triangle.png");
    let img =
        image::RgbaImage::from_raw(u32::from(SIZE), u32::from(SIZE), pixels).expect("rgba buffer");
    img.save(&baseline_path).expect("write golden baseline");
}

#[test]
fn golden_triangle_matches_baseline() {
    let pixels = render_to_pixels();
    let baseline_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/baselines");
    let baseline_path = format!("{baseline_dir}/triangle.png");
    let baseline_bytes = std::fs::read(&baseline_path).expect("golden baseline is committed");
    let baseline = image::load_from_memory(&baseline_bytes)
        .expect("baseline PNG decodes")
        .to_rgba8()
        .to_vec();

    assert_eq!(
        pixels.len(),
        baseline.len(),
        "rendered size differs from baseline"
    );
    let mut max_diff = 0u8;
    let mut diffs_above = 0usize;
    for (a, b) in pixels.iter().zip(baseline.iter()) {
        let d = a.abs_diff(*b);
        if d > TOLERANCE {
            diffs_above += 1;
        }
        if d > max_diff {
            max_diff = d;
        }
    }
    // Vendor rasterization and interpolation differ at triangle edges.
    let total_pixels = usize::from(SIZE) * usize::from(SIZE);
    let diff_basis_points = diffs_above * 10_000 / total_pixels;
    assert!(
        diffs_above * 20 < total_pixels,
        "golden mismatch: {diffs_above}/{total_pixels} pixels ({}.{:02}%) exceed tolerance {TOLERANCE}, max_diff={max_diff}",
        diff_basis_points / 100,
        diff_basis_points % 100
    );
}

#[test]
fn prepared_viewport_renders_rectangular_extent() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let uniform = identity_uniform([1.0, 1.0, 1.0, 1.0], 1.0);
    let cam = camera_looking_at_origin();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let prepared = offscreen.prepare_scene(&[PreparedSceneSource {
        mesh: &mesh,
        uniform,
        visible: true,
        wireframe: false,
        contact: None,
    }]);
    let spec = ViewportSpec {
        size_px: [96, 48],
        background: [0.78, 0.80, 0.82, 1.0],
    };

    let pixels = pollster::block_on(offscreen.render_prepared_viewport_with_deadline(
        &prepared,
        &cam,
        spec,
        test_render_deadline(),
    ))
    .expect("render prepared viewport");

    assert_eq!(pixels.len(), 96 * 48 * 4);
}

#[test]
fn prepared_scene_opacity_blends_with_background() {
    let _gpu = gpu_test_lock();
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let cam = camera_looking_at_origin();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let spec = ViewportSpec {
        size_px: [SIZE, SIZE],
        background: [0.0, 0.0, 0.0, 1.0],
    };

    let opaque_uniform = identity_uniform([1.0, 0.0, 0.0, 1.0], 1.0);
    let opaque = offscreen.prepare_scene(&[PreparedSceneSource {
        mesh: &mesh,
        uniform: opaque_uniform,
        visible: true,
        wireframe: false,
        contact: None,
    }]);
    let opaque_pixels = pollster::block_on(offscreen.render_prepared_viewport_with_deadline(
        &opaque,
        &cam,
        spec,
        test_render_deadline(),
    ))
    .expect("render opaque");

    let transparent_uniform = identity_uniform([1.0, 0.0, 0.0, 1.0], 0.5);
    let transparent = offscreen.prepare_scene(&[PreparedSceneSource {
        mesh: &mesh,
        uniform: transparent_uniform,
        visible: true,
        wireframe: false,
        contact: None,
    }]);
    let transparent_pixels = pollster::block_on(offscreen.render_prepared_viewport_with_deadline(
        &transparent,
        &cam,
        spec,
        test_render_deadline(),
    ))
    .expect("render transparent");

    let opaque_center = pixel_at(&opaque_pixels, usize::from(SIZE), 32, 32);
    let transparent_center = pixel_at(&transparent_pixels, usize::from(SIZE), 32, 32);

    assert!(
        transparent_center[0] > 16,
        "transparent triangle did not render: {transparent_center:?}"
    );
    assert!(
        transparent_center[0] < opaque_center[0],
        "opacity did not reduce red channel: transparent={transparent_center:?} opaque={opaque_center:?}"
    );
}
