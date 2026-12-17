#![allow(
    clippy::expect_used,
    reason = "sculpt buffer tests assert byte layouts and update outcomes"
)]

use super::{GpuMesh, SculptGeometry};
use glam::Vec3;
use occluview_core::Vertex;
use occluview_core::test_support::render_triangle_mesh;

#[test]
fn a_rejected_wireframe_geometry_write_keeps_the_existing_buffers() {
    let _gpu = occluview_core::test_support::acquire_render_test_guard("render");
    let offscreen = pollster::block_on(crate::Offscreen::new()).expect("offscreen init");
    let mesh = render_triangle_mesh().expect("valid triangle mesh");
    let device = offscreen.renderer().device();
    let queue = offscreen.renderer().queue();
    let mut gpu_mesh = GpuMesh::upload(device, queue, &mesh);
    let vertex_capacity = gpu_mesh.vertex_capacity_bytes;
    let index_capacity = gpu_mesh.index_capacity_bytes;

    let outcome = gpu_mesh.write_sculpt_geometry(
        device,
        queue,
        SculptGeometry {
            vertices: &[Vertex::at(Vec3::ZERO); 4],
            indices: &[0, 1, 2],
            draw_wireframe: true,
        },
    );

    assert!(outcome.is_none());
    assert_eq!(gpu_mesh.vertex_capacity_bytes, vertex_capacity);
    assert_eq!(gpu_mesh.index_capacity_bytes, index_capacity);
    assert_eq!(gpu_mesh.vertex_count, 3);
    assert_eq!(gpu_mesh.live_index_count, 3);
}
