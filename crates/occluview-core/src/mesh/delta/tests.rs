//! Tests that a difference restores a mesh bit for bit, both ways.

use bytemuck::cast_slice;
use glam::Vec3;

use super::*;

/// A strip of `quads` quads in the XY plane.
fn strip(quads: u32) -> Mesh {
    let vertices = (0..=quads)
        .flat_map(|x| {
            [
                Vertex::at(Vec3::new(x as f32, 0.0, 0.0)),
                Vertex::at(Vec3::new(x as f32, 1.0, 0.0)),
            ]
        })
        .collect();
    let indices = (0..quads)
        .flat_map(|quad| {
            let a = quad * 2;
            [a, a + 2, a + 1, a + 1, a + 2, a + 3]
        })
        .collect();
    Mesh::new(Some("strip".into()), vertices, indices).expect("valid strip")
}

fn assert_same(left: &Mesh, right: &Mesh) {
    assert_eq!(
        cast_slice::<Vertex, u8>(left.vertices()),
        cast_slice::<Vertex, u8>(right.vertices())
    );
    assert_eq!(left.indices(), right.indices());
    assert_eq!(left.geometry_id(), right.geometry_id());
    assert_eq!(left.topology_id(), right.topology_id());
    assert_eq!(left.bbox(), right.bbox());
}

fn moved(mesh: &Mesh, rows: &[usize]) -> Mesh {
    let mut vertices = mesh.vertices().to_vec();
    for &row in rows {
        vertices[row].position[2] = 3.0;
        vertices[row].normal[0] = -0.0;
    }
    mesh.with_sculpted_vertices(vertices).expect("same count")
}

#[test]
fn moved_rows_restore_and_go_forward_again_bit_for_bit() {
    let before = strip(4000);
    before.warm_bvh();
    let after = moved(&before, &[0, 1, 2, 4095, 4096, 4097, 8001]);
    let back = MeshDelta::between(&after, &before);

    let (restored, forward) = back.apply(&after).expect("taken against this mesh");
    assert_same(&restored, &before);
    assert!(restored.bvh_is_ready(), "unchanged triangles keep the tree");

    let (again, _) = forward
        .apply(&restored)
        .expect("goes forward from the restored");
    assert_same(&again, &after);
}

#[test]
fn the_difference_costs_the_changed_rows_and_not_the_mesh() {
    let before = strip(20_000);
    let after = moved(&before, &[10, 11, 12]);
    let back = MeshDelta::between(&after, &before);
    assert!(
        back.bytes() < 1024,
        "three rows must not cost {} bytes",
        back.bytes()
    );
}

#[test]
fn appended_and_removed_rows_restore_both_ways() {
    let before = strip(3);
    let longer = strip(5);
    let after = before
        .with_sculpted_geometry(longer.vertices().to_vec(), longer.indices().to_vec())
        .expect("valid geometry");

    let shrink = MeshDelta::between(&after, &before);
    let (restored, grow) = shrink.apply(&after).expect("taken against this mesh");
    assert_same(&restored, &before);
    let (again, shrink_again) = grow.apply(&restored).expect("goes forward");
    assert_same(&again, &after);
    let (restored_again, _) = shrink_again.apply(&again).expect("goes back");
    assert_same(&restored_again, &before);
}

#[test]
fn a_difference_refuses_a_mesh_it_was_not_taken_against() {
    let before = strip(3);
    let after = moved(&before, &[1]);
    let back = MeshDelta::between(&after, &before);
    assert!(back.apply(&before).is_none());
    assert!(back.apply(&moved(&before, &[1])).is_none());
}
