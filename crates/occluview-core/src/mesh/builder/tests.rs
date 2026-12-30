//! Tests for mesh builder budgets, vertex splitting and validation.

use std::mem::size_of;

use glam::Vec3;

use crate::error::CoreError;
use crate::mesh::Vertex;

use super::{BYTES_PER_INDEX, BYTES_PER_VERTEX, MeshBuilder};

#[test]
fn geometry_that_outgrows_its_file_is_refused_rather_than_allocated() {
    let input_bytes = 1_000;
    let mut builder = MeshBuilder::new().from_input_of(input_bytes);
    for _ in 0..10_000 {
        let index = builder.push_vertex(Vertex::at(Vec3::ZERO));
        builder.push_triangle(index, index, index);
    }
    let error = builder.build().expect_err("the budget must be reported");
    assert!(
        matches!(error, CoreError::MeshOutgrewItsSource { .. }),
        "unexpected error: {error}"
    );
}

#[test]
fn the_geometry_budget_allows_at_least_a_fourfold_expansion() {
    let vertices = 1_000;
    let input_bytes = vertices * 16;
    let mut builder = MeshBuilder::new().from_input_of(input_bytes);
    for _ in 0..vertices {
        let index = builder.push_vertex(Vertex::at(Vec3::ZERO));
        builder.push_triangle(index, index, index);
    }
    let mesh = builder.build().expect("a scan-shaped mesh fits");
    assert_eq!(mesh.vertices().len(), vertices);
    let realistic_ratio = 4;
    assert!(
        MeshBuilder::MAX_GEOMETRY_BYTES_PER_INPUT_BYTE > realistic_ratio,
        "the budget must sit above what a real scan reaches"
    );
}

#[test]
fn a_mesh_four_times_its_input_size_builds_within_the_budget() {
    let vertices = 1_000;
    let input_bytes = vertices * 12;
    let mut builder = MeshBuilder::new().from_input_of(input_bytes);
    for _ in 0..vertices {
        let index = builder.push_vertex(Vertex::at(Vec3::ZERO));
        builder.push_triangle(index, index, index);
    }
    let mesh = builder.build().expect("a fourfold mesh fits the budget");
    assert_eq!(mesh.vertices().len(), vertices);
    assert_eq!(mesh.indices().len(), vertices * 3);
}

#[test]
fn the_byte_budget_admits_its_limit_and_refuses_one_byte_less() {
    let mut at_limit = MeshBuilder::new().from_input_of(4);
    at_limit.push_vertex(Vertex::at(Vec3::ZERO));
    at_limit.push_triangle(0, 0, 0);
    let mesh = at_limit.build().expect("48 bytes fit a 48-byte budget");
    assert_eq!(mesh.vertices().len(), 1);

    let mut over_limit = MeshBuilder::new().from_input_of(3);
    over_limit.push_vertex(Vertex::at(Vec3::ZERO));
    over_limit.push_triangle(0, 0, 0);
    assert!(
        matches!(
            over_limit.build(),
            Err(CoreError::MeshOutgrewItsSource { .. })
        ),
        "one byte less must refuse the triangle"
    );
}

#[test]
fn an_over_budget_vertex_returns_the_last_stored_index() {
    let mut empty = MeshBuilder::new().from_input_of(0);
    assert_eq!(empty.push_vertex(Vertex::at(Vec3::ZERO)), 0);

    let mut builder = MeshBuilder::new().from_input_of(3);
    assert_eq!(builder.push_vertex(Vertex::at(Vec3::ZERO)), 0);
    assert_eq!(
        builder.push_vertex(Vertex::at(Vec3::X)),
        0,
        "the dropped vertex repeats the last stored index"
    );
    assert!(
        matches!(builder.build(), Err(CoreError::MeshOutgrewItsSource { .. })),
        "a dropped vertex must fail finalization"
    );
}

#[test]
fn a_builder_with_no_source_has_no_budget() {
    let mut builder = MeshBuilder::new();
    for _ in 0..10_000 {
        builder.push_vertex(Vertex::at(Vec3::ZERO));
    }
    let mesh = builder.build().expect("no source, no ceiling");
    assert_eq!(mesh.vertices().len(), 10_000);
}

#[test]
fn preview_build_keeps_authored_normals_and_skips_the_principal_frame() {
    let mut builder = MeshBuilder::new();
    for position in [Vec3::ZERO, Vec3::X, Vec3::Y] {
        builder.push_vertex(Vertex::at(position).with_normal(Vec3::Y));
    }
    builder.push_triangle(0, 1, 2);
    let mesh = builder.build_for_preview().expect("valid preview mesh");
    assert!(
        mesh.vertices()
            .iter()
            .all(|vertex| vertex.normal == [0.0, 1.0, 0.0])
    );
    assert!(mesh.principal_frame_cached().is_none());
}

#[test]
fn a_point_cloud_builder_ignores_pushed_indices() {
    let mut builder = MeshBuilder::new().as_point_cloud();
    builder.push_vertex(Vertex::at(Vec3::ZERO));
    builder.push_vertex(Vertex::at(Vec3::X));
    builder.push_triangle(0, 1, 7);
    let mesh = builder
        .build()
        .expect("point clouds skip triangle validation");
    assert!(mesh.is_point_cloud());
    assert!(mesh.indices().is_empty());
    assert_eq!(mesh.vertices().len(), 2);
}

fn corner_mesh() -> MeshBuilder {
    let mut builder = MeshBuilder::new();
    for position in [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::ONE] {
        builder.push_vertex(Vertex::at(position));
    }
    builder.push_triangle(0, 1, 2);
    builder.push_triangle(0, 2, 3);
    builder
}

#[test]
fn a_vertex_on_a_texture_seam_is_copied_once_per_coordinate() {
    let mut builder = corner_mesh();
    builder.set_corner_uvs(&[
        [0.0, 0.0],
        [1.0, 0.0],
        [0.0, 1.0],
        [0.5, 0.5],
        [0.0, 1.0],
        [1.0, 1.0],
    ]);
    let mesh = builder.build().expect("valid mesh");
    assert_eq!(mesh.triangle_count(), 2);
    assert_eq!(mesh.vertices().len(), 5);
    let at = |corner: usize| mesh.vertices()[mesh.indices()[corner] as usize];
    assert_eq!((at(0).position, at(0).uv), ([0.0; 3], [0.0, 0.0]));
    assert_eq!((at(3).position, at(3).uv), ([0.0; 3], [0.5, 0.5]));
    assert_eq!(
        mesh.indices()[2],
        mesh.indices()[4],
        "agreeing corners share"
    );
}

#[test]
fn two_corners_with_the_same_seam_coordinate_share_the_copy() {
    let mut builder = corner_mesh();
    builder.push_triangle(0, 3, 1);
    builder.set_corner_uvs(&[
        [0.0, 0.0],
        [1.0, 0.0],
        [0.0, 1.0],
        [0.5, 0.5],
        [0.0, 1.0],
        [1.0, 1.0],
        [0.5, 0.5],
        [1.0, 1.0],
        [1.0, 0.0],
    ]);
    let mesh = builder.build().expect("valid mesh");
    assert_eq!(mesh.vertices().len(), 5, "one copy of vertex 0, not two");
    assert_eq!(mesh.indices()[3], mesh.indices()[6]);
}

#[test]
fn signed_zero_is_not_a_seam() {
    let mut builder = corner_mesh();
    builder.set_corner_uvs(&[
        [0.0, 0.0],
        [1.0, 0.0],
        [0.0, 1.0],
        [-0.0, -0.0],
        [0.0, 1.0],
        [1.0, 1.0],
    ]);
    assert_eq!(builder.build().expect("valid mesh").vertices().len(), 4);
}

#[test]
fn a_list_out_of_step_with_the_indices_changes_nothing() {
    let mut builder = corner_mesh();
    builder.set_corner_uvs(&[[0.25, 0.25]; 5]);
    let mesh = builder.build().expect("valid mesh");
    assert_eq!(mesh.vertices().len(), 4);
    assert!(mesh.vertices().iter().all(|vertex| vertex.uv == [0.0, 0.0]));
}

#[test]
fn corner_uvs_do_not_turn_an_out_of_range_index_into_a_copy() {
    let mut builder = MeshBuilder::new();
    for position in [Vec3::ZERO, Vec3::X, Vec3::Y] {
        builder.push_vertex(Vertex::at(position));
    }
    builder.push_triangle(0, 0, 3);
    builder.set_corner_uvs(&[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]);
    assert!(matches!(
        builder.build(),
        Err(CoreError::IndexOutOfRange {
            at_index: 2,
            value: 3,
            vertex_count: 3
        })
    ));
}

#[test]
fn out_of_range_indices_do_not_declare_a_uv_channel() {
    let mut builder = MeshBuilder::new().as_point_cloud();
    for position in [Vec3::ZERO, Vec3::X, Vec3::Y] {
        builder.push_vertex(Vertex::at(position));
    }
    builder.push_triangle(0, 0, 3);
    builder.set_corner_uvs(&[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]);
    assert!(
        !builder
            .build()
            .expect("point clouds skip index validation")
            .has_uvs()
    );
}

#[test]
fn a_declared_uv_channel_counts_even_when_every_coordinate_is_zero() {
    let mut marked = corner_mesh();
    marked.mark_texture_coordinates();
    assert!(marked.build().expect("valid mesh").has_uvs());

    let mut cornered = corner_mesh();
    cornered.set_corner_uvs(&[[0.0, 0.0]; 6]);
    let mesh = cornered.build().expect("valid mesh");
    assert!(mesh.vertices().iter().all(|vertex| vertex.uv == [0.0, 0.0]));
    assert!(mesh.has_uvs());
}

#[test]
fn byte_charges_match_the_vertex_and_index_layouts() {
    assert_eq!(
        BYTES_PER_VERTEX,
        size_of::<Vertex>() as u64,
        "the vertex charge must track the vertex layout"
    );
    assert_eq!(
        BYTES_PER_INDEX,
        size_of::<u32>() as u64,
        "the index charge must track the index width"
    );
}

#[test]
fn point_cloud_builder_keeps_the_stated_unit() {
    let mut builder = MeshBuilder::new()
        .with_millimeters_per_unit(1000.0)
        .as_point_cloud();
    builder.push_vertex(Vertex::at(Vec3::ZERO));
    builder.push_vertex(Vertex::at(Vec3::new(0.001, 0.0, 0.0)));
    let mesh = builder
        .build()
        .expect("a point cloud has no indices to validate");
    assert!(mesh.is_point_cloud());
    assert!(
        !mesh.is_in_millimeters(),
        "with_millimeters_per_unit(1000.0) states that one coordinate unit is 1000 mm"
    );
}

#[test]
fn audit_core_050_2_preview_builder_keeps_stated_unit() {
    let mut builder = MeshBuilder::new().with_millimeters_per_unit(1000.0);
    for position in [Vec3::ZERO, Vec3::X, Vec3::Y] {
        builder.push_vertex(Vertex::at(position));
    }
    builder.push_triangle(0, 1, 2);
    let mesh = builder
        .build_for_preview()
        .expect("a valid preview triangle mesh builds");
    assert!(
        !mesh.is_in_millimeters(),
        "build_for_preview must keep the unit stated by with_millimeters_per_unit(1000.0)"
    );
}
