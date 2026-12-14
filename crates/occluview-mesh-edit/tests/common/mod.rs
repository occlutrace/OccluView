//! Fixtures shared by the bridge-split integration tests.

use glam::{Affine3A, Vec3};
use occluview_core::{Mesh, Vertex};
use occluview_mesh_edit::CoreBridgeSplitResult;

/// Closed U-shaped solid used by the finite-disc tests.
pub fn extruded_u_bridge() -> Mesh {
    let outline = [
        [-10.0, -10.0],
        [10.0, -10.0],
        [10.0, 10.0],
        [6.0, 10.0],
        [6.0, -6.0],
        [-6.0, -6.0],
        [-6.0, 10.0],
        [-10.0, 10.0],
    ];
    let mut vertices = Vec::with_capacity(outline.len() * 2);
    for z in [-1.0, 1.0] {
        vertices.extend(outline.iter().map(|&[x, y]| Vertex::at(Vec3::new(x, y, z))));
    }
    let faces = [
        [1, 2, 3],
        [1, 3, 4],
        [0, 1, 4],
        [0, 4, 5],
        [0, 5, 6],
        [0, 6, 7],
    ];
    let count = u32::try_from(outline.len()).expect("small fixture");
    let mut indices = Vec::new();
    for [a, b, c] in faces {
        indices.extend([c, b, a, a + count, b + count, c + count]);
    }
    for edge in 0..outline.len() {
        let next = (edge + 1) % outline.len();
        let a = u32::try_from(edge).expect("small fixture");
        let b = u32::try_from(next).expect("small fixture");
        indices.extend([a, b, b + count, a, b + count, a + count]);
    }
    Mesh::new(Some("U bridge".to_string()), vertices, indices).expect("closed U bridge")
}

/// Signed gap along `normal` between the nearest Part A and Part B vertices,
/// in world space.
pub fn world_gap(
    result: &CoreBridgeSplitResult,
    transform: Affine3A,
    center: Vec3,
    normal: Vec3,
) -> f32 {
    let normal = normal.normalize();
    let positive_min = result
        .part_a
        .vertices()
        .iter()
        .map(|vertex| {
            (transform.transform_point3(Vec3::from_array(vertex.position)) - center).dot(normal)
        })
        .fold(f32::INFINITY, f32::min);
    let negative_max = result
        .part_b
        .vertices()
        .iter()
        .map(|vertex| {
            (transform.transform_point3(Vec3::from_array(vertex.position)) - center).dot(normal)
        })
        .fold(f32::NEG_INFINITY, f32::max);
    positive_min - negative_max
}
