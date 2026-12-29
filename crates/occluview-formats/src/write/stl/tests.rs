//! Tests for the binary STL export writer.

use occluview_core::{Mesh, MeshTexture, Vertex};

use super::*;

#[test]
fn writes_unit_normals_at_small_and_large_coordinate_scales() {
    for scale in [1.0e-6, 1.0e12, f32::MAX] {
        let mesh = Mesh::new(
            None,
            vec![
                Vertex::at(glam::Vec3::ZERO),
                Vertex::at(glam::Vec3::Y * scale),
                Vertex::at(glam::Vec3::Z * scale),
            ],
            vec![0, 1, 2],
        )
        .expect("a finite triangle");
        let mut bytes = Vec::new();
        let mut report = MeshWriteReport::new(MeshWriteFormat::StlBinary, &mesh);
        write_mesh(&mut bytes, &mesh, MeshWriteOptions::default(), &mut report)
            .expect("write a finite triangle");
        let normal: Vec<f32> = bytes[84..96]
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(f32::from_le_bytes)
            .collect();
        assert_eq!(normal, [1.0, 0.0, 0.0], "scale {scale}");
    }
}

#[test]
fn rejects_point_clouds() {
    let mesh = Mesh::point_cloud(
        Some("cloud".to_string()),
        vec![
            Vertex::at(glam::Vec3::new(0.0, 0.0, 0.0)),
            Vertex::at(glam::Vec3::new(1.0, 0.0, 0.0)),
            Vertex::at(glam::Vec3::new(0.0, 1.0, 0.0)),
        ],
    );
    let mut bytes = Vec::new();
    let mut report = MeshWriteReport {
        format: MeshWriteFormat::StlBinary,
        vertices: 3,
        triangles: 0,
        warnings: Vec::new(),
    };

    let error = write_mesh(&mut bytes, &mesh, MeshWriteOptions::default(), &mut report)
        .expect_err("point cloud should be rejected");
    assert!(error.to_string().contains("triangle mesh"));
    assert!(
        bytes.is_empty(),
        "a rejected export must not write a partial file"
    );
    assert!(
        report.warnings.is_empty(),
        "a rejected export must not claim a lossy conversion it never performed"
    );
}

#[test]
fn reports_every_payload_it_cannot_write() {
    let mut mesh = Mesh::new(
        None,
        vec![
            Vertex::at(glam::Vec3::ZERO)
                .with_color([1, 2, 3, 4])
                .with_uv([0.0, 0.0]),
            Vertex::at(glam::Vec3::X).with_uv([1.0, 0.0]),
            Vertex::at(glam::Vec3::Y).with_uv([0.0, 1.0]),
        ],
        vec![0, 1, 2],
    )
    .expect("a triangle mesh");
    mesh.set_texture(MeshTexture::new(1, 1, vec![9, 8, 7, 6]));
    let mut bytes = Vec::new();
    let mut report = MeshWriteReport::new(MeshWriteFormat::StlBinary, &mesh);

    write_mesh(&mut bytes, &mesh, MeshWriteOptions::default(), &mut report).expect("write stl");

    assert_eq!(
        report.warnings,
        vec![
            MeshWriteWarning::VertexColorsNotWritten,
            MeshWriteWarning::UvsNotWritten,
            MeshWriteWarning::TextureImageNotWritten,
        ],
        "STL keeps none of these payloads"
    );
}

#[test]
fn a_degenerate_triangle_writes_a_finite_facet_normal() {
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(glam::Vec3::ZERO),
            Vertex::at(glam::Vec3::X),
            Vertex::at(glam::Vec3::X * 2.0),
        ],
        vec![0, 1, 2],
    )
    .expect("collinear positions form a valid triangle");
    let mut bytes = Vec::new();
    let mut report = MeshWriteReport::new(MeshWriteFormat::StlBinary, &mesh);

    write_mesh(&mut bytes, &mesh, MeshWriteOptions::default(), &mut report).expect("write stl");

    let normal: Vec<f32> = bytes[84..96]
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(f32::from_le_bytes)
        .collect();
    assert_eq!(normal, [0.0, 0.0, 1.0]);
}

#[test]
fn writes_expected_binary_length_for_one_triangle() {
    let mesh =
        occluview_core::test_support::simple_triangle_mesh(Some("sample")).expect("sample mesh");
    let mut bytes = Vec::new();
    let report = crate::write::write_mesh(
        &mut bytes,
        &mesh,
        MeshWriteFormat::StlBinary,
        MeshWriteOptions::default(),
    )
    .expect("write stl");

    assert_eq!(report.format, MeshWriteFormat::StlBinary);
    assert_eq!(report.vertices, 3);
    assert_eq!(report.triangles, 1);
    assert_eq!(bytes.len(), 80 + 4 + 50);
    assert_eq!(&bytes[80..84], &1u32.to_le_bytes());
}

#[test]
fn stl_ignores_non_finite_vertex_normals_and_uvs() {
    let uv_mesh = Mesh::new(
        None,
        vec![
            Vertex::at(glam::Vec3::ZERO).with_uv([f32::NAN, 0.0]),
            Vertex::at(glam::Vec3::X),
            Vertex::at(glam::Vec3::Y),
        ],
        vec![0, 1, 2],
    )
    .expect("a finite triangle");
    let mut bytes = Vec::new();
    let report = crate::write::write_mesh(
        &mut bytes,
        &uv_mesh,
        MeshWriteFormat::StlBinary,
        MeshWriteOptions::default(),
    )
    .expect("STL writes no texture coordinates");
    assert_eq!(bytes.len(), 80 + 4 + 50);
    assert!(report.warnings.contains(&MeshWriteWarning::UvsNotWritten));

    let normal_mesh = Mesh::new_preserving_sculpt_normals(
        None,
        vec![
            Vertex::at(glam::Vec3::ZERO).with_normal(glam::Vec3::new(f32::NAN, 0.0, 0.0)),
            Vertex::at(glam::Vec3::X),
            Vertex::at(glam::Vec3::Y),
        ],
        vec![0, 1, 2],
    )
    .expect("a finite triangle");
    let mut bytes = Vec::new();
    crate::write::write_mesh(
        &mut bytes,
        &normal_mesh,
        MeshWriteFormat::StlBinary,
        MeshWriteOptions::default(),
    )
    .expect("STL writes only a facet normal");
    assert_eq!(bytes.len(), 80 + 4 + 50);
}

#[test]
fn a_non_finite_triangle_writes_a_finite_facet_normal() {
    let mesh = Mesh::new_preserving_sculpt_normals(
        None,
        vec![
            Vertex::at(glam::Vec3::ZERO),
            Vertex::at(glam::Vec3::new(f32::INFINITY, 1.0, 1.0)),
            Vertex::at(glam::Vec3::new(1.0, 1.0, 1.0)),
        ],
        vec![0, 1, 2],
    )
    .expect("shape is valid even though a position is not");
    let mut bytes = Vec::new();
    let mut report = MeshWriteReport::new(MeshWriteFormat::StlBinary, &mesh);
    write_mesh(&mut bytes, &mesh, MeshWriteOptions::default(), &mut report)
        .expect("write a triangle with a non-finite position");
    let normal: Vec<f32> = bytes[84..96]
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(f32::from_le_bytes)
        .collect();
    assert_eq!(normal, [0.0, 0.0, 1.0]);
}

/// A PLY with `element face 0` imports as a point cloud with no triangles.
#[test]
fn refuses_a_ply_with_no_faces_before_writing_a_file() {
    let ply = b"ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 0\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n";
    let mesh = crate::ply::read(ply).expect("an empty face element is valid PLY");
    assert_eq!(mesh.kind(), MeshKind::PointCloud);
    assert_eq!(mesh.triangle_count(), 0);

    let directory = tempfile::tempdir().expect("temp directory");
    let destination = directory.path().join("empty-scan.stl");
    let error = crate::write::write_mesh_to_new_file(
        &destination,
        &mesh,
        MeshWriteFormat::StlBinary,
        MeshWriteOptions::default(),
    )
    .expect_err("STL requires at least one triangle");

    assert_eq!(
        error.to_string(),
        "malformed STL at offset 0: STL export requires a triangle mesh; point clouds are not supported",
        "the rejection names the format and the unsupported mesh kind"
    );
    assert!(
        !destination.exists(),
        "a rejected STL export must not create the destination"
    );
    assert!(
        std::fs::read_dir(directory.path())
            .expect("read directory")
            .find_map(Result::ok)
            .is_none(),
        "a rejected export must leave no temporary behind"
    );
}

#[test]
fn an_out_of_range_index_error_names_the_stl_format() {
    let mesh =
        occluview_core::test_support::simple_triangle_mesh(Some("sample")).expect("sample mesh");
    let error = mesh_vertex_position(&mesh, 3).expect_err("index 3 is outside the mesh");
    assert!(
        error.to_string().starts_with("malformed STL at offset 0:"),
        "the export diagnostic must name the format: {error}"
    );
}
