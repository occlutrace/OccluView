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

/// The tree may refuse a box only when no triangle inside it is hit, also for rays aimed at
/// the border and the vertices of a flat sheet, where the box has no thickness.
#[test]
fn the_tree_finds_every_hit_the_triangle_test_accepts() {
    let side = 9_u32;
    let height = |x: u32, y: u32| if (x + y).is_multiple_of(3) { 0.37 } else { 0.0 };
    let mut vertices = Vec::new();
    for y in 0..side {
        for x in 0..side {
            vertices.push(Vertex::at(Vec3::new(
                x as f32 * 0.3 - 1.1,
                y as f32 * 0.7 - 2.3,
                height(x, y),
            )));
        }
    }
    let mut indices = Vec::new();
    for y in 0..side - 1 {
        for x in 0..side - 1 {
            let a = y * side + x;
            indices.extend_from_slice(&[a, a + 1, a + side, a + 1, a + side + 1, a + side]);
        }
    }
    let tree = TriangleBvh::build(&vertices, &indices);
    let mut hits = 0;
    for origin in [Vec3::new(0.1, 0.1, 10.0), Vec3::new(-7.3, 3.9, 21.7)] {
        for target in &vertices {
            let direction = (Vec3::from_array(target.position) - origin).normalize();
            let nearest = indices
                .as_chunks::<3>()
                .0
                .iter()
                .filter_map(|&[a, b, c]| {
                    let corner = |index| vertex_position(&vertices, index);
                    ray_triangle(origin, direction, corner(a), corner(b), corner(c))
                })
                .map(|(distance, _)| distance)
                .min_by(f32::total_cmp);
            let picked = tree.pick(
                PickRay {
                    vertices: &vertices,
                    indices: &indices,
                    origin,
                    direction,
                },
                |_| true,
            );
            assert_eq!(picked.map(|hit| hit.distance), nearest, "ray to {target:?}");
            hits += usize::from(nearest.is_some());
        }
    }
    assert!(hits > 100, "the rays must exercise real hits, got {hits}");
}

#[test]
fn a_ray_with_a_zero_component_hits_on_the_border_of_a_flat_box() {
    let vertices = [
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(1.0, 1.0, 0.0),
    ]
    .map(Vertex::at)
    .to_vec();
    let indices = vec![0, 1, 2];
    let tree = TriangleBvh::build(&vertices, &indices);

    // Both signs of zero: the middle of the edge at the box's maximum in x, and the middle of
    // the edge at its minimum in y.
    for (origin, direction) in [
        (Vec3::new(1.0, 0.5, 1.0), Vec3::new(0.0, 0.0, -1.0)),
        (Vec3::new(0.5, 0.0, 1.0), Vec3::new(-0.0, -0.0, -1.0)),
    ] {
        let hit = tree.pick(
            PickRay {
                vertices: &vertices,
                indices: &indices,
                origin,
                direction,
            },
            |_| true,
        );
        let distance = hit.expect("the edge is part of the triangle").distance;
        assert!((distance - 1.0).abs() < 1e-6, "{origin}: {distance}");
    }
}

#[test]
fn no_tree_outgrows_its_node_limit() {
    for count in (1..=200).chain([1023, 1024, 1025, 4097]) {
        let (vertices, indices) = stacked_triangles(count);
        let tree = TriangleBvh::build(&vertices, &indices);
        assert!(tree.nodes.len() <= node_limit(count), "{count} triangles");
        assert_eq!(
            tree.nodes.capacity(),
            node_limit(count),
            "{count} triangles"
        );
    }
    // 16 triangles: 8 nodes of 36 bytes, 16 indices of 4 and 16 bounds of 36.
    assert_eq!(
        TriangleBvh::peak_memory_bytes_for_triangles(16),
        288 + 64 + 576
    );
}
