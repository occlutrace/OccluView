//! Point-cloud splat tests for the offscreen renderer.

#![allow(
    clippy::expect_used,
    reason = "point-cloud tests assert renderer setup and splat pixel counts"
)]

mod common;

use occluview_render::Offscreen;

use common::{
    camera_looking_at_origin, count_lit_pixels, dark_thumbnail_spec, gpu_test_lock, pixel_luma,
    point_cloud_mesh, test_render_deadline,
};

fn render_point_cloud_to_pixels() -> Vec<u8> {
    let _gpu = gpu_test_lock();
    let mesh = point_cloud_mesh();
    let cam = camera_looking_at_origin();
    let offscreen = pollster::block_on(Offscreen::new()).expect("offscreen init");
    let spec = dark_thumbnail_spec();
    pollster::block_on(offscreen.render_with_deadline(&mesh, &cam, spec, test_render_deadline()))
        .expect("render")
}

#[test]
fn point_cloud_renders_readable_splats() {
    let pixels = render_point_cloud_to_pixels();
    let non_bg = count_lit_pixels(&pixels);
    assert!(
        non_bg > 80,
        "point cloud stayed sparse ({non_bg} non-bg pixels); expected readable splats"
    );
    assert!(
        non_bg < 400,
        "point cloud splats grew too large ({non_bg} non-bg pixels)"
    );
}

#[test]
fn point_cloud_splat_edges_use_fractional_coverage() {
    let pixels = render_point_cloud_to_pixels();
    let lumas: Vec<i32> = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| pixel_luma(pixel))
        .collect();
    let background = *lumas.iter().min().expect("point-cloud pixels");
    let peak = *lumas.iter().max().expect("point-cloud pixels");

    assert!(
        lumas
            .iter()
            .any(|&luma| luma > background + 15 && luma < peak - 15),
        "splat edges must blend between the background and the point colour: background={background}, peak={peak}"
    );
}
