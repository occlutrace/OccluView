//! Integration tests for the core-mesh adapter: buffer round trips, face edits,
//! component queries, repair, and sculpt commits.
#![allow(
    clippy::float_cmp,
    reason = "adapter round-trip tests compare exact stored float values"
)]

use glam::Vec3;
use occluview_core::{CoreError, Mesh, MeshBuilder, MeshTexture, Vertex};
use occluview_mesh_edit::{
    EditVertex, FaceSelection, MeshEditOptions, MeshTopology, SculptSessionBuffers,
    crop_mesh_to_selected_faces, delete_selected_faces_in_mesh, invert_mesh_orientation,
    mesh_edit_buffers_from_mesh, mesh_from_edit_buffers_like,
};

mod fills_and_components;

struct Session {
    vertices: Vec<EditVertex>,
    indices: Vec<u32>,
}

impl SculptSessionBuffers for Session {
    fn sculpt_vertices(&self) -> &[EditVertex] {
        &self.vertices
    }

    fn sculpt_indices(&self) -> &[u32] {
        &self.indices
    }
}

fn vertex_at(x: f32, y: f32, z: f32) -> Vertex {
    Vertex::at(Vec3::new(x, y, z))
}

#[test]
fn colored_and_uv_vertices_round_trip_through_buffers() {
    let mut mesh = Mesh::new(
        Some("edit-me".into()),
        vec![
            Vertex::at(Vec3::new(0.0, 0.0, 0.0))
                .with_normal(Vec3::X)
                .with_color([10, 20, 30, 255])
                .with_uv([0.0, 0.0]),
            Vertex::at(Vec3::new(1.0, 0.0, 0.0))
                .with_normal(Vec3::Y)
                .with_color([40, 50, 60, 255])
                .with_uv([1.0, 0.0]),
            Vertex::at(Vec3::new(0.0, 1.0, 0.0))
                .with_normal(Vec3::Z)
                .with_color([70, 80, 90, 255])
                .with_uv([0.0, 1.0]),
        ],
        vec![0, 1, 2],
    )
    .expect("valid");
    let texture = MeshTexture::new(2, 1, vec![1, 2, 3, 4, 5, 6, 7, 8]);
    mesh.set_texture(texture.clone());

    let buffers = mesh_edit_buffers_from_mesh(&mesh);
    let rebuilt = mesh_from_edit_buffers_like(&mesh, buffers).expect("round trip");

    assert_eq!(rebuilt.name(), Some("edit-me"));
    assert_eq!(rebuilt.vertices(), mesh.vertices());
    assert_eq!(rebuilt.indices(), mesh.indices());
    let rebuilt_texture = rebuilt.texture().expect("texture restored");
    assert_eq!(rebuilt_texture.width(), texture.width());
    assert_eq!(rebuilt_texture.height(), texture.height());
    assert_eq!(rebuilt_texture.rgba(), texture.rgba());
}

#[test]
fn same_position_vertices_with_distinct_attributes_remain_distinct() {
    let mesh = Mesh::new(
        Some("duplicate".into()),
        vec![
            Vertex::at(Vec3::new(1.0, 1.0, 1.0))
                .with_normal(Vec3::X)
                .with_color([1, 2, 3, 4])
                .with_uv([0.1, 0.2]),
            Vertex::at(Vec3::new(1.0, 1.0, 1.0))
                .with_normal(Vec3::Y)
                .with_color([9, 8, 7, 6])
                .with_uv([0.9, 0.8]),
            Vertex::at(Vec3::new(2.0, 0.0, 0.0)).with_normal(Vec3::Z),
        ],
        vec![0, 1, 2],
    )
    .expect("valid");

    let buffers = mesh_edit_buffers_from_mesh(&mesh);
    assert_eq!(buffers.vertices[0].position, buffers.vertices[1].position);
    assert_ne!(buffers.vertices[0].color, buffers.vertices[1].color);
    assert_ne!(buffers.vertices[0].uv, buffers.vertices[1].uv);

    let rebuilt = mesh_from_edit_buffers_like(&mesh, buffers).expect("round trip");
    assert_eq!(
        rebuilt.vertices()[0].position,
        rebuilt.vertices()[1].position
    );
    assert_ne!(rebuilt.vertices()[0].color, rebuilt.vertices()[1].color);
    assert_ne!(rebuilt.vertices()[0].uv, rebuilt.vertices()[1].uv);
}

#[test]
fn point_cloud_round_trip_stays_point_cloud() {
    let mesh = Mesh::point_cloud(
        Some("cloud".into()),
        vec![
            Vertex::at(Vec3::new(0.0, 0.0, 0.0)).with_uv([0.0, 0.0]),
            Vertex::at(Vec3::new(1.0, 2.0, 3.0)).with_color([5, 6, 7, 255]),
        ],
    );

    let buffers = mesh_edit_buffers_from_mesh(&mesh);
    assert_eq!(buffers.topology, MeshTopology::PointCloud);
    assert!(buffers.indices.is_empty());

    let rebuilt = mesh_from_edit_buffers_like(&mesh, buffers).expect("round trip");
    assert!(rebuilt.is_point_cloud());
    assert_eq!(rebuilt.name(), Some("cloud"));
    assert_eq!(rebuilt.vertices(), mesh.vertices());
}

#[test]
fn invalid_triangle_indices_are_rejected() {
    let source = Mesh::new(
        Some("tri".into()),
        vec![
            vertex_at(0.0, 0.0, 0.0),
            vertex_at(1.0, 0.0, 0.0),
            vertex_at(0.0, 1.0, 0.0),
        ],
        vec![0, 1, 2],
    )
    .expect("valid");
    let mut buffers = mesh_edit_buffers_from_mesh(&source);
    buffers.indices = vec![0, 1, 99];

    let err = mesh_from_edit_buffers_like(&source, buffers).expect_err("invalid indices");
    assert!(matches!(err, CoreError::IndexOutOfRange { .. }));
}

#[test]
fn triangle_buffers_with_a_partial_triangle_are_rejected() {
    let source = Mesh::new(
        Some("tri".into()),
        vec![
            vertex_at(0.0, 0.0, 0.0),
            vertex_at(1.0, 0.0, 0.0),
            vertex_at(0.0, 1.0, 0.0),
        ],
        vec![0, 1, 2],
    )
    .expect("valid");
    let mut buffers = mesh_edit_buffers_from_mesh(&source);
    buffers.indices = vec![0, 1];

    let err = mesh_from_edit_buffers_like(&source, buffers).expect_err("partial triangle");
    assert!(matches!(
        err,
        CoreError::IndexCountNotMultipleOfThree { index_count: 2 }
    ));
}

#[test]
fn point_cloud_buffers_with_indices_are_rejected() {
    let source = Mesh::point_cloud(
        Some("cloud".into()),
        vec![Vertex::at(Vec3::new(0.0, 0.0, 0.0))],
    );
    let mut buffers = mesh_edit_buffers_from_mesh(&source);
    buffers.indices = vec![0, 0, 0];

    let err = mesh_from_edit_buffers_like(&source, buffers).expect_err("point cloud has indices");
    assert!(matches!(err, CoreError::Geometry(message) if message.contains("point cloud")));
}

#[test]
fn core_delete_selected_faces_preserves_mesh_metadata_and_reports() {
    let mut mesh = Mesh::new(
        Some("editable".into()),
        vec![
            Vertex::at(Vec3::new(0.0, 0.0, 0.0))
                .with_color([10, 20, 30, 255])
                .with_uv([0.0, 0.0]),
            Vertex::at(Vec3::new(1.0, 0.0, 0.0))
                .with_color([40, 50, 60, 255])
                .with_uv([1.0, 0.0]),
            Vertex::at(Vec3::new(0.0, 1.0, 0.0))
                .with_color([70, 80, 90, 255])
                .with_uv([0.0, 1.0]),
            Vertex::at(Vec3::new(1.0, 1.0, 0.0))
                .with_color([100, 110, 120, 255])
                .with_uv([1.0, 1.0]),
        ],
        vec![0, 1, 2, 1, 3, 2],
    )
    .expect("valid mesh");
    let texture = MeshTexture::new(1, 1, vec![1, 2, 3, 4]);
    mesh.set_texture(texture.clone());

    let output = delete_selected_faces_in_mesh(
        &mesh,
        &FaceSelection::new(vec![true, false]),
        MeshEditOptions {
            compact_vertices: true,
            ..MeshEditOptions::default()
        },
    )
    .expect("delete through core");

    assert_eq!(output.report.input_triangles, 2);
    assert_eq!(output.report.output_triangles, 1);
    assert_eq!(output.report.removed_triangles, 1);
    assert_eq!(output.mesh.name(), Some("editable"));
    assert_eq!(output.mesh.indices(), &[0, 1, 2]);
    assert_eq!(output.mesh.vertices().len(), 3);
    assert_eq!(output.mesh.vertices()[0].color, [40, 50, 60, 255]);
    assert_eq!(output.mesh.vertices()[0].uv, [1.0, 0.0]);
    let output_texture = output.mesh.texture().expect("texture preserved");
    assert_eq!(output_texture.width(), texture.width());
    assert_eq!(output_texture.height(), texture.height());
    assert_eq!(output_texture.rgba(), texture.rgba());
    assert_ne!(output.mesh.topology_id(), mesh.topology_id());
}

#[test]
fn core_crop_keeps_only_selected_faces_and_reports_removal() {
    let mesh = Mesh::new(
        Some("croppable".into()),
        vec![
            vertex_at(0.0, 0.0, 0.0),
            vertex_at(1.0, 0.0, 0.0),
            vertex_at(0.0, 1.0, 0.0),
            vertex_at(1.0, 1.0, 0.0),
        ],
        vec![0, 1, 2, 1, 3, 2],
    )
    .expect("valid mesh");

    let output = crop_mesh_to_selected_faces(
        &mesh,
        &FaceSelection::new(vec![true, false]),
        MeshEditOptions {
            compact_vertices: true,
            ..MeshEditOptions::default()
        },
    )
    .expect("crop through core");

    assert_eq!(output.report.input_triangles, 2);
    assert_eq!(output.report.output_triangles, 1);
    assert_eq!(output.report.removed_triangles, 1);
    assert_eq!(output.mesh.vertices().len(), 3);
    assert_eq!(output.mesh.vertices()[0].position, [0.0, 0.0, 0.0]);
    assert_eq!(output.mesh.vertices()[1].position, [1.0, 0.0, 0.0]);
    assert_eq!(output.mesh.vertices()[2].position, [0.0, 1.0, 0.0]);
    assert_eq!(output.mesh.indices(), &[0, 1, 2]);
    assert_eq!(output.mesh.name(), Some("croppable"));
}

#[test]
fn core_edit_drops_texture_when_surviving_uvs_are_all_zero() {
    let mut mesh = Mesh::new(
        Some("zero-uv".into()),
        vec![
            Vertex::at(Vec3::new(0.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(1.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(0.0, 1.0, 0.0)),
        ],
        vec![0, 1, 2],
    )
    .expect("valid mesh");
    mesh.set_texture(MeshTexture::new(1, 1, vec![9, 9, 9, 255]));

    let output = invert_mesh_orientation(&mesh, None).expect("invert through core");

    assert!(output.mesh.texture().is_none());
}

#[test]
fn core_edit_drops_texture_when_the_only_non_zero_uv_face_is_removed() {
    let mut mesh = Mesh::new(
        Some("removed-uv".into()),
        vec![
            vertex_at(0.0, 0.0, 0.0).with_uv([0.5, 0.5]),
            vertex_at(1.0, 0.0, 0.0),
            vertex_at(0.0, 1.0, 0.0),
            vertex_at(5.0, 0.0, 0.0),
            vertex_at(6.0, 0.0, 0.0),
            vertex_at(5.0, 1.0, 0.0),
        ],
        vec![0, 1, 2, 3, 4, 5],
    )
    .expect("valid mesh");
    mesh.set_texture(MeshTexture::new(1, 1, vec![3, 4, 5, 255]));

    let output = delete_selected_faces_in_mesh(
        &mesh,
        &FaceSelection::new(vec![true, false]),
        MeshEditOptions {
            compact_vertices: true,
            ..MeshEditOptions::default()
        },
    )
    .expect("delete through core");

    assert_eq!(output.mesh.vertices().len(), 3);
    assert!(output.mesh.texture().is_none());
}

#[test]
fn core_edit_keeps_texture_when_one_surviving_uv_is_non_zero() {
    let mut mesh = Mesh::new(
        Some("mixed-uv".into()),
        vec![
            Vertex::at(Vec3::new(0.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(1.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(0.0, 1.0, 0.0)).with_uv([0.5, 0.5]),
        ],
        vec![0, 1, 2],
    )
    .expect("valid mesh");
    mesh.set_texture(MeshTexture::new(1, 1, vec![7, 8, 9, 255]));

    let output = invert_mesh_orientation(&mesh, None).expect("invert through core");

    let texture = output
        .mesh
        .texture()
        .expect("one non-zero UV keeps the texture");
    assert_eq!(texture.rgba(), [7, 8, 9, 255]);
}

#[test]
fn core_edit_keeps_a_declared_uv_channel_after_its_only_non_zero_face_is_removed() {
    let mut builder = MeshBuilder::new();
    builder.push_vertex(vertex_at(0.0, 0.0, 0.0).with_uv([0.5, 0.5]));
    for [x, y] in [[1.0, 0.0], [0.0, 1.0], [5.0, 0.0], [6.0, 0.0], [5.0, 1.0]] {
        builder.push_vertex(vertex_at(x, y, 0.0));
    }
    builder.push_triangle(0, 1, 2);
    builder.push_triangle(3, 4, 5);
    // The source declares texture coordinates, so zeros are coordinates too.
    builder.mark_texture_coordinates();
    let mut mesh = builder.build().expect("valid mesh");
    mesh.set_texture(MeshTexture::new(1, 1, vec![3, 4, 5, 255]));

    let output = delete_selected_faces_in_mesh(
        &mesh,
        &FaceSelection::new(vec![true, false]),
        MeshEditOptions {
            compact_vertices: true,
            ..MeshEditOptions::default()
        },
    )
    .expect("delete through core");

    assert_eq!(output.mesh.vertices().len(), 3);
    assert!(output.mesh.has_uvs());
    assert!(output.mesh.texture().is_some());
}
