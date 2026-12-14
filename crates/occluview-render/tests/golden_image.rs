//! Golden-image and feature tests for the offscreen renderer.
//!
//! `golden_triangle_matches_baseline` fails when the number of channel samples
//! that differ from the committed baseline by more than `TOLERANCE` exceeds one
//! twentieth of the pixel count. `regenerate_golden_triangle` is `#[ignore]`d;
//! run `cargo test -p occluview-render --test golden_image -- --ignored
//! regenerate_golden_triangle` after an intentional shader change.

#![allow(clippy::expect_used)]

mod common;

use common::{
    camera_looking_at_origin, dark_thumbnail_spec, gpu_test_lock, test_render_deadline, SIZE,
};
use occluview_core::test_support::render_triangle_mesh;
use occluview_render::{Offscreen, ThumbnailSpec};

const TOLERANCE: u8 = 8; // per-channel diff allowed
const TRANSPARENT_THUMBNAIL_BACKGROUND: [f64; 4] = [0.0, 0.0, 0.0, 0.0];

/// Committed triangle baseline.
const TRIANGLE_BASELINE: &str =
    concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/baselines/triangle.png");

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
    let img =
        image::RgbaImage::from_raw(u32::from(SIZE), u32::from(SIZE), pixels).expect("rgba buffer");
    img.save(TRIANGLE_BASELINE).expect("write golden baseline");
}

#[test]
fn golden_triangle_matches_baseline() {
    let pixels = render_to_pixels();
    let baseline_bytes = std::fs::read(TRIANGLE_BASELINE).expect("golden baseline is committed");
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
    // Count differing channel samples, not pixels: fewer than one sample per
    // twenty pixels may exceed `TOLERANCE`.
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
