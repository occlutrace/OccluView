//! Point-cloud splat tests for the offscreen renderer.

#![allow(clippy::expect_used)]

mod common;

use common::{
    camera_looking_at_origin, dark_thumbnail_spec, gpu_test_lock, test_render_deadline,
};
use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, Vertex};
use occluview_render::Offscreen;

/// A small point cloud: 5 points spread across the view.
fn point_cloud_mesh() -> Mesh {
    use occluview_core::MeshKind;
    let mut b = MeshBuilder::new();
    for (x, y) in [
        (-0.5, -0.5),
        (0.5, -0.5),
        (0.0, 0.5),
        (-0.3, 0.0),
        (0.3, 0.0),
    ] {
        b.push_vertex(Vertex::at(Vec3::new(x, y, 0.0)).with_normal(Vec3::Z));
    }
    let _ = MeshKind::PointCloud; // document intent
    b.as_point_cloud().build().expect("valid point cloud")
}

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
    let non_bg = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] > 50 || px[1] > 50 || px[2] > 50)
        .count();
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
        .map(|pixel| i32::from(pixel[0]) + i32::from(pixel[1]) + i32::from(pixel[2]))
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
