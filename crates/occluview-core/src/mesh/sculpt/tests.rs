//! Tests for sculpted mesh snapshots and cache handling.

use glam::Vec3;

use crate::mesh::{MeshBuilder, MeshTexture};

use super::*;

fn v(x: f32, y: f32, z: f32) -> Vertex {
    Vertex::at(Vec3::new(x, y, z))
}

#[test]
fn sculpted_mesh_refits_a_warm_bvh_for_the_next_pick() {
    let mesh = Mesh::new(
        Some("tri".into()),
        vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
        vec![0, 1, 2],
    )
    .expect("valid mesh");
    mesh.warm_bvh();

    let moved = mesh
        .vertices()
        .iter()
        .map(|vertex| Vertex::at(Vec3::from_array(vertex.position) + Vec3::new(0.0, 0.0, 5.0)))
        .collect();
    let sculpted = mesh
        .with_sculpted_vertices(moved)
        .expect("same vertex count");
    assert!(sculpted.bvh_is_ready());

    let hit = sculpted
        .pick_ray_local(Vec3::new(0.25, 0.25, 10.0), -Vec3::Z, |_| true)
        .expect("refitted tree should hit the moved triangle");
    assert_eq!(hit.0, 0);
    assert!((hit.1.z - 5.0).abs() < 1e-5);
}

#[test]
fn an_uncached_sculpt_snapshot_holds_the_same_geometry_without_the_caches() {
    let mesh = Mesh::new(
        Some("tri".into()),
        vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
        vec![0, 1, 2],
    )
    .expect("valid mesh");
    mesh.warm_bvh();

    let moved: Vec<Vertex> = mesh
        .vertices()
        .iter()
        .map(|vertex| Vertex::at(Vec3::from_array(vertex.position) + Vec3::new(0.0, 0.0, 5.0)))
        .collect();
    let snapshot = mesh
        .with_sculpted_vertices_uncached(moved.clone())
        .expect("same vertex count");

    assert_eq!(snapshot.vertices(), moved.as_slice());
    assert_eq!(snapshot.indices(), mesh.indices());
    assert_eq!(snapshot.topology_id(), mesh.topology_id());
    assert!(
        !snapshot.bvh_is_ready(),
        "the undo baseline must not pay for a BVH refit"
    );
    let box_of_snapshot = snapshot.bbox();
    assert!((box_of_snapshot.min.z - 5.0).abs() < 1e-5);
    assert!((box_of_snapshot.max.z - 5.0).abs() < 1e-5);

    assert!(mesh.with_sculpted_vertices_uncached(Vec::new()).is_none());
}

#[test]
fn sculpted_geometry_rejects_malformed_indices() {
    let mesh = Mesh::new(
        Some("tri".into()),
        vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
        vec![0, 1, 2],
    )
    .expect("valid mesh");
    let vertices = mesh.vertices().to_vec();

    assert!(
        mesh.with_sculpted_geometry(vertices.clone(), Vec::new())
            .is_none()
    );
    assert!(
        mesh.with_sculpted_geometry(vertices.clone(), vec![0, 1])
            .is_none()
    );
    assert!(
        mesh.with_sculpted_geometry(vertices, vec![0, 1, 3])
            .is_none()
    );
}

#[test]
fn sculpted_vertices_require_the_current_vertex_count() {
    let mesh = Mesh::new(
        Some("tri".into()),
        vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
        vec![0, 1, 2],
    )
    .expect("valid mesh");

    assert!(mesh.with_sculpted_vertices(Vec::new()).is_none());
}

#[test]
fn sculpted_vertex_positions_keep_topology_and_mint_geometry_identity() {
    let mesh = Mesh::new(
        Some("tri".into()),
        vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
        vec![0, 1, 2],
    )
    .expect("valid mesh");
    let topology_id = mesh.topology_id();
    let geometry_id = mesh.geometry_id();

    let sculpted = mesh
        .with_sculpted_vertices(mesh.vertices().to_vec())
        .expect("same vertex count");

    assert_eq!(sculpted.topology_id(), topology_id);
    assert_ne!(sculpted.geometry_id(), geometry_id);
}

#[test]
fn sculpted_vertices_recompute_the_principal_frame() {
    let mesh = Mesh::new(
        Some("tri".into()),
        vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
        vec![0, 1, 2],
    )
    .expect("valid mesh");
    let moved: Vec<Vertex> = mesh
        .vertices()
        .iter()
        .map(|vertex| Vertex::at(Vec3::from_array(vertex.position) + Vec3::new(0.0, 0.0, 5.0)))
        .collect();

    let sculpted = mesh
        .with_sculpted_vertices(moved)
        .expect("same vertex count");
    let frame = sculpted
        .principal_frame_cached()
        .expect("the moved triangle has a frame");

    assert!(
        (frame.centroid - Vec3::new(1.0 / 3.0, 1.0 / 3.0, 5.0)).length() < 1e-5,
        "the frame must describe the new positions: {}",
        frame.centroid
    );
}

/// A flat strip longer than it is wide, like a dental arch.
fn arch_like_mesh() -> Mesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for step in 0..16u32 {
        let x = f32::from(u16::try_from(step).expect("small")) * 2.0;
        vertices.push(v(x, 0.0, 0.0));
        vertices.push(v(x, 1.0, 0.0));
        if step > 0 {
            let base = (step - 1) * 2;
            indices.extend_from_slice(&[base, base + 1, base + 2]);
            indices.extend_from_slice(&[base + 1, base + 3, base + 2]);
        }
    }
    Mesh::new(Some("arch".into()), vertices, indices).expect("valid mesh")
}

#[test]
fn the_cold_snapshot_keeps_the_principal_frame_and_loses_only_the_box() {
    let mesh = arch_like_mesh();
    let frame = mesh
        .principal_frame_cached()
        .expect("the fixture should have a frame");

    let vertices = mesh.vertices().to_vec();
    let cold = mesh
        .with_sculpted_vertices_uncached(vertices)
        .expect("same vertex count");

    let restored = cold
        .principal_frame_cached()
        .expect("the cold snapshot must keep the frame it cannot recompute");
    assert!(
        (restored.centroid - frame.centroid).length() < 1e-6,
        "the frame should be the one the layer already had"
    );
    assert!(
        !cold.bbox_is_cached(),
        "the bounding box is the cache this form exists to skip"
    );
}

#[test]
fn reading_the_box_caches_it() {
    let cold = arch_like_mesh()
        .with_sculpted_vertices_uncached(arch_like_mesh().vertices().to_vec())
        .expect("same vertex count");
    assert!(!cold.bbox_is_cached());
    let _ignored = cold.bbox();
    assert!(cold.bbox_is_cached(), "bbox() should fill the cache");
}

#[test]
fn sculpted_geometry_keeps_a_texture_when_the_declared_uv_channel_is_all_zero() {
    let mut builder = MeshBuilder::new().with_name("uv-zero");
    for position in [Vec3::ZERO, Vec3::X, Vec3::Y] {
        builder.push_vertex(Vertex::at(position));
    }
    builder.mark_texture_coordinates();
    builder.push_triangle(0, 1, 2);
    let mut mesh = builder.build().expect("valid mesh");
    mesh.set_texture(MeshTexture::white_1x1());

    let rebuilt = mesh
        .with_sculpted_geometry(mesh.vertices().to_vec(), vec![0, 1, 2])
        .expect("valid topology");

    assert!(rebuilt.has_uvs());
    assert!(rebuilt.texture().is_some());
    assert_eq!(rebuilt.name(), Some("uv-zero"));
}

#[test]
fn a_sculpted_geometry_snapshot_keeps_source_texture_and_given_normals() {
    let side = 17_usize;
    let mut builder = MeshBuilder::new().with_name("sculpted");
    let mut ids = Vec::with_capacity(side * side);
    for row in 0..side {
        for column in 0..side {
            let position = Vec3::new(column as f32, row as f32, 0.0);
            ids.push(builder.push_vertex(Vertex::at(position)));
        }
    }
    builder.mark_texture_coordinates();
    for row in 0..side - 1 {
        for column in 0..side - 1 {
            let base = row * side + column;
            builder.push_triangle(ids[base], ids[base + 1], ids[base + side]);
            builder.push_triangle(ids[base + 1], ids[base + side + 1], ids[base + side]);
        }
    }
    let mut mesh = builder.build().expect("valid mesh");
    mesh.set_texture(MeshTexture::white_1x1());

    let sculpted: Vec<Vertex> = mesh
        .vertices()
        .iter()
        .map(|vertex| vertex.with_normal(Vec3::Y))
        .collect();
    let snapshot = mesh
        .with_sculpted_geometry(sculpted.clone(), mesh.indices().to_vec())
        .expect("valid topology");

    assert_eq!(
        snapshot.vertices(),
        sculpted.as_slice(),
        "the snapshot must keep the normals the sculpt stage supplied"
    );
    assert!(snapshot.has_uvs());
    assert!(snapshot.texture().is_some());
}

#[test]
fn sculpted_geometry_keeps_the_source_unit() {
    // Positions are metres: `new_in_unit` states that one coordinate unit is 1000 mm.
    let positions = vec![v(0.0, 0.0, 0.0), v(0.001, 0.0, 0.0), v(0.0, 0.001, 0.0)];
    let source = Mesh::new_in_unit(1000.0, Some("metres".into()), positions, vec![0, 1, 2])
        .expect("valid triangle");
    assert!(
        !source.is_in_millimeters(),
        "the source states 1000 mm per coordinate unit"
    );

    let rebuilt = source
        .with_sculpted_geometry(source.vertices().to_vec(), source.indices().to_vec())
        .expect("valid topology");
    assert_eq!(
        rebuilt.vertices(),
        source.vertices(),
        "the sculpted copy holds the source coordinates unchanged"
    );
    assert!(
        !rebuilt.is_in_millimeters(),
        "one coordinate unit of the copy is still 1000 mm, so it is not in millimeters"
    );
}

#[test]
fn a_frame_computed_on_first_call_equals_the_eager_one() {
    let corners: Vec<Vertex> = [Vec3::ZERO, Vec3::X * 3.0, Vec3::Y * 2.0, Vec3::Z]
        .map(Vertex::at)
        .to_vec();
    let indices = vec![0, 2, 1, 0, 1, 3, 1, 2, 3, 0, 3, 2];
    let eager = Mesh::new(None, corners.clone(), indices.clone()).expect("mesh");
    let lazy = Mesh::new_preserving_sculpt_normals(None, corners, indices).expect("mesh");

    let frame = eager.principal_frame_cached().expect("frame");
    let computed = lazy.principal_frame_cached().expect("frame");
    assert_eq!(computed.centroid, frame.centroid);
    assert_eq!(computed.axes, frame.axes);
}
