//! Fixtures and the projection-gap helper shared by the bridge-split integration tests.

use glam::{Affine3A, Vec3};
use occluview_core::{Mesh, Vertex};
use occluview_mesh_edit::CoreBridgeSplitResult;

/// Closed U-shaped solid in millimeters: outer bounds x and y in [-10, 10], z in [-1, 1];
/// material covers y in [-10, -6] for every x, and y in [-10, 10] for x in [-10, -6] or [6, 10].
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

/// Closed octahedron with vertices at radius 10 mm, each face subdivided three times, plus a
/// closed right tetrahedron with 0.01 mm legs from (50, 0, 0) along the positive axes; two
/// disconnected components.
pub fn dense_octahedron_with_tetrahedron_debris() -> Mesh {
    let mut vertices = vec![
        Vertex::at([0.0, 0.0, 10.0].into()),
        Vertex::at([0.0, 0.0, -10.0].into()),
        Vertex::at([10.0, 0.0, 0.0].into()),
        Vertex::at([0.0, 10.0, 0.0].into()),
        Vertex::at([-10.0, 0.0, 0.0].into()),
        Vertex::at([0.0, -10.0, 0.0].into()),
    ];
    let mut indices = vec![
        0, 2, 3, 0, 3, 4, 0, 4, 5, 0, 5, 2, 1, 3, 2, 1, 4, 3, 1, 5, 4, 1, 2, 5,
    ];
    for _ in 0..3 {
        let mut next = Vec::with_capacity(indices.len() * 4);
        for face in indices.as_chunks::<3>().0 {
            let a = face[0];
            let b = face[1];
            let c = face[2];
            let midpoint = |first: u32, second: u32, vertices: &mut Vec<Vertex>| {
                let first = Vec3::from_array(vertices[first as usize].position);
                let second = Vec3::from_array(vertices[second as usize].position);
                let index = u32::try_from(vertices.len()).expect("small fixture");
                vertices.push(Vertex::at((first + second) * 0.5));
                index
            };
            let ab = midpoint(a, b, &mut vertices);
            let bc = midpoint(b, c, &mut vertices);
            let ca = midpoint(c, a, &mut vertices);
            next.extend([a, ab, ca, ab, b, bc, ca, bc, c, ab, bc, ca]);
        }
        indices = next;
    }

    let debris = u32::try_from(vertices.len()).expect("small fixture");
    vertices.extend([
        Vertex::at([50.0, 0.0, 0.0].into()),
        Vertex::at([50.01, 0.0, 0.0].into()),
        Vertex::at([50.0, 0.01, 0.0].into()),
        Vertex::at([50.0, 0.0, 0.01].into()),
    ]);
    indices.extend([
        debris,
        debris + 2,
        debris + 1,
        debris,
        debris + 1,
        debris + 3,
        debris,
        debris + 3,
        debris + 2,
        debris + 1,
        debris + 2,
        debris + 3,
    ]);
    Mesh::new(Some("Bridge with debris".to_string()), vertices, indices).expect("closed fixture")
}

/// World-space projection gap along non-zero `normal` in millimeters: `transform` maps part
/// vertices before projection from `center`; returns minimum Part A projection minus maximum
/// Part B projection, negative when projected extents overlap; not a nearest-pair distance.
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
