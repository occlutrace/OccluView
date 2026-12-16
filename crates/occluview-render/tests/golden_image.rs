//! Golden-image tests for the offscreen renderer; regenerate the baseline with
//! `cargo test -p occluview-render --test golden_image -- --ignored regenerate_golden_triangle`.

#![allow(
    clippy::expect_used,
    reason = "golden-image tests assert fixture decoding and pixel comparisons"
)]

mod common;

use occluview_core::test_support::render_triangle_mesh;
use occluview_render::{Offscreen, ThumbnailSpec};

use common::{
    SIZE, camera_looking_at_origin, dark_thumbnail_spec, gpu_test_lock, test_render_deadline,
};

const TOLERANCE: u8 = 8; // per-channel diff allowed

const TRANSPARENT_THUMBNAIL_BACKGROUND: [f64; 4] = [0.0, 0.0, 0.0, 0.0];

const TRIANGLE_BASELINE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/golden/baselines/triangle.png"
);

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
    let total_pixels = usize::from(SIZE) * usize::from(SIZE);
    let total_samples = pixels.len();
    let diff_basis_points = diffs_above * 10_000 / total_samples;
    assert!(
        diffs_above * 20 < total_pixels,
        "golden mismatch: {diffs_above}/{total_samples} channel samples ({}.{:02}%) exceed tolerance {TOLERANCE}, max_diff={max_diff}",
        diff_basis_points / 100,
        diff_basis_points % 100
    );
}
