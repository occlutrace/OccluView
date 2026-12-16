use super::*;

/// `count` unit right triangles, one every 0.1 mm along Z.
fn stacked_triangles(count: usize) -> (Vec<Vertex>, Vec<u32>) {
    let mut vertices = Vec::with_capacity(count * 3);
    let mut indices = Vec::with_capacity(count * 3);
    for step in 0..count {
        let z = step as f32 * 0.1;
        let base = u32::try_from(vertices.len()).expect("index fits u32");
        vertices.push(Vertex::at(Vec3::new(0.0, 0.0, z)));
        vertices.push(Vertex::at(Vec3::new(1.0, 0.0, z)));
        vertices.push(Vertex::at(Vec3::new(0.0, 1.0, z)));
        indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    (vertices, indices)
}

#[test]
fn refit_moves_internal_node_bounds_with_the_vertices() {
    let (mut vertices, indices) = stacked_triangles(40);
    let mut tree = TriangleBvh::build(&vertices, &indices);
    for vertex in &mut vertices {
        vertex.position[0] += 100.0;
    }

    tree.refit(&vertices, &indices);

    let hit = tree
        .pick(
            PickRay {
                vertices: &vertices,
                indices: &indices,
                origin: Vec3::new(100.25, 0.25, 10.0),
                direction: -Vec3::Z,
            },
            |_| true,
        )
        .expect("the refit tree must find the moved stack");
    assert_eq!(hit.triangle_index, 39);
    assert!(
        (hit.point.x - 100.25).abs() < 1e-4,
        "hit at {:?}",
        hit.point
    );
    assert!((hit.point.z - 3.9).abs() < 1e-4, "hit at {:?}", hit.point);
}
