use super::*;

/// A flat square patch of `side x side` quads in z = 0.
fn patch(side: u32) -> (Vec<Vertex>, Vec<u32>) {
    let stride = side + 1;
    let vertices = (0..stride * stride)
        .map(|i| Vertex::at(Vec3::new((i % stride) as f32, (i / stride) as f32, 0.0)))
        .collect();
    let indices = (0..side * side)
        .flat_map(|quad| {
            let a = quad + quad / side;
            [a, a + 1, a + stride + 1, a, a + stride + 1, a + stride]
        })
        .collect();
    (vertices, indices)
}

fn mesh_of(vertices: &[Vertex], indices: &[u32]) -> Mesh {
    Mesh::new(None, vertices.to_vec(), indices.to_vec()).expect("patch mesh")
}

fn down(x: f32, y: f32) -> (Vec3, Vec3) {
    (Vec3::new(x, y, 100.0), -Vec3::Z)
}

/// Every probe answers as a tree built from scratch over the same arrays would.
fn assert_picks_like_a_fresh_tree(
    tree: &LivePickTree,
    vertices: &[Vertex],
    indices: &[u32],
    loose: &[usize],
    probes: &[(f32, f32)],
) {
    let fresh = mesh_of(vertices, indices);
    for &(x, y) in probes {
        let (origin, direction) = down(x, y);
        let want = fresh.pick_ray_local(origin, direction, |_| true);
        let query = LiveRayPick::new(vertices, loose, origin, direction).with_indices(indices);
        let got = tree.pick(query, |_| true);
        assert_eq!(got, want, "probe at {x}, {y}");
    }
}

#[test]
fn moved_triangles_stay_pickable_outside_their_old_boxes() {
    let (mut vertices, indices) = patch(20);
    let mut tree = LivePickTree::new(&mesh_of(&vertices, &indices)).expect("triangle mesh");
    // Lift and shift one vertex far outside every box of the built tree.
    let moved = 10 * 21 + 10;
    vertices[moved].position = [30.0, 10.0, 5.0];
    let mut changed: Vec<usize> = indices
        .as_chunks::<3>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, face)| face.contains(&(moved as u32)))
        .map(|(triangle, _)| triangle)
        .collect();

    tree.absorb(&vertices, &indices, &mut changed);

    assert!(changed.is_empty(), "moved triangles stay in the built tree");
    assert_picks_like_a_fresh_tree(
        &tree,
        &vertices,
        &indices,
        &changed,
        &[(25.0, 10.1), (10.2, 10.3), (3.3, 4.4)],
    );
}

#[test]
fn appended_triangles_are_picked_loose_and_from_their_own_tree() {
    for appended in [3, MAX_LOOSE_TRIANGLES + 1] {
        let (mut vertices, mut indices) = patch(4);
        let mut tree = LivePickTree::new(&mesh_of(&vertices, &indices)).expect("triangle mesh");
        let base = indices.len() / 3;
        for i in 0..appended {
            let x = 10.0 + i as f32 * 2.0;
            let first = vertices.len() as u32;
            for corner in [[x, 0.0], [x + 1.0, 0.0], [x, 1.0]] {
                vertices.push(Vertex::at(Vec3::new(corner[0], corner[1], 1.0)));
            }
            indices.extend([first, first + 1, first + 2]);
        }
        let mut changed: Vec<usize> = (base..base + appended).collect();

        tree.absorb(&vertices, &indices, &mut changed);

        assert_eq!(changed.is_empty(), appended > MAX_LOOSE_TRIANGLES);
        let probes = [(10.2, 0.2), (14.2, 0.2), (1.5, 1.2)];
        assert_picks_like_a_fresh_tree(&tree, &vertices, &indices, &changed, &probes);

        let mesh = mesh_of(&vertices, &indices);
        assert!(tree.install(&mesh, &indices, &mut changed));
        assert!(mesh.bvh_is_ready());
        for &(x, y) in &probes {
            let (origin, direction) = down(x, y);
            assert_eq!(
                mesh.pick_ray_local(origin, direction, |_| true),
                mesh_of(&vertices, &indices).pick_ray_local(origin, direction, |_| true),
                "installed tree at {x}, {y}"
            );
        }
    }
}

#[test]
fn a_shrunk_face_list_drops_the_removed_triangles() {
    let (vertices, mut indices) = patch(4);
    let mut tree = LivePickTree::new(&mesh_of(&vertices, &indices)).expect("triangle mesh");
    indices.truncate(indices.len() - 6);
    let mut changed = Vec::new();

    tree.absorb(&vertices, &indices, &mut changed);

    assert_picks_like_a_fresh_tree(
        &tree,
        &vertices,
        &indices,
        &changed,
        &[(3.5, 3.4), (0.5, 0.4)],
    );
}

#[test]
fn a_tree_is_not_installed_on_other_indices() {
    let (vertices, indices) = patch(2);
    let mut tree = LivePickTree::new(&mesh_of(&vertices, &indices)).expect("triangle mesh");
    let other = mesh_of(&vertices, &indices[..6]);

    assert!(!tree.install(&other, &indices, &mut Vec::new()));
    assert!(!other.bvh_is_ready());
}
