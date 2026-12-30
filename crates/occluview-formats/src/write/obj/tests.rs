//! Tests for the OBJ export writer, colors and option warnings.

use std::str;

use occluview_core::test_support::colored_uv_triangle_mesh;
use occluview_core::{Mesh, MeshTexture, Vertex};

use super::*;
use crate::write::{MeshWriteFormat, MeshWriteWarning};

fn sample_triangle_mesh() -> Mesh {
    let mut mesh = Mesh::new(
        Some("sample".to_string()),
        vec![
            Vertex::at(glam::Vec3::new(0.0, 0.0, 0.0))
                .with_normal(glam::Vec3::new(0.0, 0.0, 1.0))
                .with_color([210, 180, 120, 255])
                .with_uv([0.0, 0.0]),
            Vertex::at(glam::Vec3::new(1.0, 0.0, 0.0))
                .with_normal(glam::Vec3::new(0.0, 0.0, 1.0))
                .with_color([220, 170, 110, 255])
                .with_uv([1.0, 0.0]),
            Vertex::at(glam::Vec3::new(0.0, 1.0, 0.0))
                .with_normal(glam::Vec3::new(0.0, 0.0, 1.0))
                .with_color([230, 160, 100, 255])
                .with_uv([0.0, 1.0]),
        ],
        vec![0, 1, 2],
    )
    .expect("sample mesh");
    mesh.set_texture(MeshTexture::white_1x1());
    mesh
}

#[test]
fn bakes_an_atlas_into_vertex_colour_and_reports_the_colour_it_replaces() {
    let mesh = sample_triangle_mesh();
    assert!(
        mesh.has_vertex_colors(),
        "the fixture must carry colours for this test to mean anything"
    );
    let mut bytes = Vec::new();
    let written = crate::write::write_mesh(
        &mut bytes,
        &mesh,
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    )
    .expect("write obj");
    assert_eq!(written.format, MeshWriteFormat::Obj);
    assert_eq!(written.vertices, 3);
    assert_eq!(written.triangles, 1);
    assert_eq!(
        written.warnings,
        vec![
            MeshWriteWarning::VertexColorsNotWritten,
            MeshWriteWarning::UvsNotWritten
        ],
        "the export says what the atlas replaced and the coordinates it left behind"
    );

    let text = str::from_utf8(&bytes).expect("obj text");
    // The white atlas samples to white on every vertex.
    assert!(
        text.contains("v 0 0 0 1.000000 1.000000 1.000000"),
        "the baked colour goes on the vertex:\n{text}"
    );
    assert!(
        !text.contains("0.823529"),
        "the replaced colour is not written as well:\n{text}"
    );
    // No image travels, so `vt` would reference nothing.
    assert!(
        !text.contains("vt "),
        "no dangling texture coordinates are written:\n{text}"
    );
    assert!(text.contains("f 1//1 2//2 3//3"));
}

#[test]
fn keeps_vertex_colours_when_there_is_no_atlas() {
    let mut mesh = sample_triangle_mesh();
    mesh.clear_texture();
    let mut bytes = Vec::new();
    let written = crate::write::write_mesh(
        &mut bytes,
        &mesh,
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    )
    .expect("write obj");
    assert!(
        written.warnings.is_empty(),
        "nothing was lost: {:?}",
        written.warnings
    );
    let text = str::from_utf8(&bytes).expect("obj text");
    assert!(text.contains("v 0 0 0 0.823529 0.705882 0.470588"));
}

#[test]
fn preserves_point_cloud_vertices_with_obj_point_elements() {
    let mesh = Mesh::point_cloud(
        Some("cloud".to_string()),
        vec![
            Vertex::at(glam::Vec3::new(1.0, 2.0, 3.0))
                .with_normal(glam::Vec3::Z)
                .with_color([11, 22, 33, 255]),
            Vertex::at(glam::Vec3::new(4.0, 5.0, 6.0)).with_normal(glam::Vec3::Z),
        ],
    );
    let mut bytes = Vec::new();
    crate::write::write_mesh(
        &mut bytes,
        &mesh,
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    )
    .expect("write point-cloud obj");
    let text = str::from_utf8(&bytes).expect("obj text");
    assert!(text.contains("p 1 2"));

    let round_trip = crate::obj::read(&bytes).expect("read point-cloud obj");
    assert!(round_trip.is_point_cloud());
    assert_eq!(round_trip.vertices().len(), 2);
    assert_eq!(
        round_trip.vertices()[0].position,
        mesh.vertices()[0].position
    );
    assert_eq!(round_trip.vertices()[0].color, [11, 22, 33, 255]);
}

#[test]
fn obj_round_trip_preserves_small_positions_normals_and_uvs() {
    for scale in [1e-9, 1.0, 1e9] {
        let vertices = vec![
            Vertex::at(glam::Vec3::new(scale, -scale, scale / 3.0))
                .with_normal(glam::Vec3::new(0.123_456_79, 0.987_654_3, 1e-7))
                .with_uv([1e-8, 1.0 / 7.0]),
            Vertex::at(glam::Vec3::new(2.0 * scale, -scale, scale / 3.0))
                .with_normal(glam::Vec3::Z)
                .with_uv([0.25, 0.75]),
            Vertex::at(glam::Vec3::new(scale, scale, scale / 3.0))
                .with_normal(glam::Vec3::Z)
                .with_uv([0.75, 0.25]),
        ];
        for mesh in [
            Mesh::new_for_preview(None, vertices.clone(), vec![0, 1, 2]).expect("triangle"),
            Mesh::point_cloud(None, vertices),
        ] {
            let mut bytes = Vec::new();
            crate::write::write_mesh(
                &mut bytes,
                &mesh,
                MeshWriteFormat::Obj,
                MeshWriteOptions::default(),
            )
            .expect("write OBJ");
            let restored =
                crate::obj::read_shaded(&bytes, crate::MeshShading::AsWritten).expect("read OBJ");
            assert_eq!(restored.kind(), mesh.kind());
            assert_eq!(restored.indices(), mesh.indices());
            for (actual, expected) in restored.vertices().iter().zip(mesh.vertices()) {
                assert_eq!(actual.position, expected.position, "scale {scale}");
                assert_eq!(actual.normal, expected.normal, "scale {scale}");
                assert_eq!(actual.uv[0], expected.uv[0], "scale {scale}");
                assert!(
                    (actual.uv[1] - expected.uv[1]).abs() <= f32::EPSILON,
                    "scale {scale}: UV origin conversion"
                );
            }
        }
    }
}

/// Positions round-trip bit-exactly, including negative zero; the flipped `t`
/// coordinate is compared within `f32::EPSILON`.
#[test]
fn coordinate_rendering_is_pinned() {
    let mesh = Mesh::new(
        Some("pin".to_string()),
        vec![
            Vertex::at(glam::Vec3::new(0.0, -0.0, 1.0 / 3.0)).with_uv([0.0, 1.0 / 7.0]),
            Vertex::at(glam::Vec3::new(-1.0, 2.123_456_7, -1e-7)),
            Vertex::at(glam::Vec3::new(12_345.679, f32::MIN_POSITIVE, 1.0)),
        ],
        vec![0, 1, 2],
    )
    .expect("pin mesh");
    let mut bytes = Vec::new();
    crate::write::write_mesh(
        &mut bytes,
        &mesh,
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    )
    .expect("write obj");
    let restored =
        crate::obj::read_shaded(&bytes, crate::MeshShading::AsWritten).expect("read OBJ");
    for (actual, expected) in restored.vertices().iter().zip(mesh.vertices()) {
        assert_eq!(
            actual.position.map(f32::to_bits),
            expected.position.map(f32::to_bits)
        );
        assert_eq!(actual.uv[0].to_bits(), expected.uv[0].to_bits());
        assert!((actual.uv[1] - expected.uv[1]).abs() <= f32::EPSILON);
    }
}

#[test]
fn a_control_character_in_the_mesh_name_is_replaced() {
    let mesh = colored_uv_triangle_mesh(Some("upper\njaw")).expect("sample mesh");
    let mut bytes = Vec::new();
    crate::write::write_mesh(
        &mut bytes,
        &mesh,
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    )
    .expect("write obj");
    let text = str::from_utf8(&bytes).expect("obj text");
    assert!(
        text.starts_with("o upper_jaw\n"),
        "a control character must not break the header line:\n{text}"
    );
}

#[test]
fn a_blank_mesh_name_falls_back_to_the_export_name() {
    let mesh = colored_uv_triangle_mesh(Some("  \t ")).expect("sample mesh");
    let mut bytes = Vec::new();
    crate::write::write_mesh(
        &mut bytes,
        &mesh,
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    )
    .expect("write obj");
    let text = str::from_utf8(&bytes).expect("obj text");
    assert!(
        text.starts_with("o OccluViewExport\n"),
        "a blank name falls back to the export name:\n{text}"
    );
}

#[test]
fn obj_omits_normals_and_coordinates_when_the_options_exclude_them() {
    let mut mesh = sample_triangle_mesh();
    mesh.clear_texture();
    let options = MeshWriteOptions::default()
        .with_normals(false)
        .with_uvs(false);
    let mut bytes = Vec::new();
    let written = crate::write::write_mesh(&mut bytes, &mesh, MeshWriteFormat::Obj, options)
        .expect("write obj");
    let text = str::from_utf8(&bytes).expect("obj text");
    assert!(
        text.contains("f 1 2 3"),
        "faces reference positions only:\n{text}"
    );
    assert!(!text.contains("vn "), "no normals are written:\n{text}");
    assert!(!text.contains("vt "), "no coordinates are written:\n{text}");
    assert!(
        written.warnings.contains(&MeshWriteWarning::UvsNotWritten),
        "the dropped coordinates are reported: {:?}",
        written.warnings
    );
}

#[test]
fn obj_omits_only_normals_when_the_options_exclude_them() {
    let mut mesh = sample_triangle_mesh();
    mesh.clear_texture();
    let options = MeshWriteOptions::default().with_normals(false);
    let mut bytes = Vec::new();
    let written = crate::write::write_mesh(&mut bytes, &mesh, MeshWriteFormat::Obj, options)
        .expect("write obj");
    assert!(
        written.warnings.is_empty(),
        "nothing was lost: {:?}",
        written.warnings
    );
    let text = str::from_utf8(&bytes).expect("obj text");
    assert!(!text.contains("vn "), "no normals are written:\n{text}");
    assert!(text.contains("vt 0 1"), "coordinates are written:\n{text}");
    assert!(
        text.contains("f 1/1 2/2 3/3"),
        "faces reference positions and coordinates:\n{text}"
    );
}

#[test]
fn obj_reports_vertex_alpha_it_cannot_write() {
    let mut mesh = sample_triangle_mesh();
    mesh.clear_texture();
    let mut vertices = mesh.vertices().to_vec();
    vertices[0].color = [10, 20, 30, 128];
    let mesh = Mesh::new(Some("sample".to_string()), vertices, vec![0, 1, 2]).expect("mesh");

    let mut bytes = Vec::new();
    let written = crate::write::write_mesh(
        &mut bytes,
        &mesh,
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    )
    .expect("write obj");

    assert_eq!(
        written.warnings,
        vec![MeshWriteWarning::VertexAlphaNotWritten]
    );
    let text = str::from_utf8(&bytes).expect("obj text");
    assert!(
        text.contains("v 0 0 0 0.039216 0.078431 0.117647\n"),
        "only RGB is written:\n{text}"
    );
}

#[test]
fn obj_omits_vertex_colors_when_the_options_exclude_them() {
    let mut mesh = sample_triangle_mesh();
    mesh.clear_texture();
    let options = MeshWriteOptions::default().with_vertex_colors(false);

    let mut bytes = Vec::new();
    let written = crate::write::write_mesh(&mut bytes, &mesh, MeshWriteFormat::Obj, options)
        .expect("write obj");

    assert_eq!(
        written.warnings,
        vec![MeshWriteWarning::VertexColorsNotWritten]
    );
    let text = str::from_utf8(&bytes).expect("obj text");
    assert!(
        text.contains("v 0 0 0\n"),
        "vertices carry positions only:\n{text}"
    );
    assert!(
        !text.contains("0.823529"),
        "the excluded colors are not written:\n{text}"
    );
}

#[test]
fn obj_with_the_texture_option_off_keeps_stored_colors_and_coordinates() {
    let mesh = sample_triangle_mesh();
    let options = MeshWriteOptions::default().with_texture(false);

    let mut bytes = Vec::new();
    let written = crate::write::write_mesh(&mut bytes, &mesh, MeshWriteFormat::Obj, options)
        .expect("write obj");

    assert_eq!(
        written.warnings,
        vec![MeshWriteWarning::TextureImageNotWritten]
    );
    let text = str::from_utf8(&bytes).expect("obj text");
    assert!(
        text.contains("v 0 0 0 0.823529 0.705882 0.470588"),
        "the stored color is kept:\n{text}"
    );
    assert!(
        !text.contains("1.000000"),
        "the atlas is not baked:\n{text}"
    );
    assert!(text.contains("vt 0 1"), "coordinates are written:\n{text}");
    assert!(
        text.contains("f 1/1/1 2/2/2 3/3/3"),
        "faces reference both:\n{text}"
    );
}

#[test]
fn every_color_value_survives_a_round_trip() {
    let vertices = (0..=u8::MAX)
        .map(|value| Vertex::at(glam::Vec3::Z).with_color([value, 255 - value, value / 2, 255]))
        .collect();
    let mesh = Mesh::point_cloud(None, vertices);
    let mut bytes = Vec::new();
    crate::write::write_mesh(
        &mut bytes,
        &mesh,
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    )
    .expect("write obj");
    let restored = crate::obj::read(&bytes).expect("read obj");
    for (actual, expected) in restored.vertices().iter().zip(mesh.vertices()) {
        assert_eq!(actual.color, expected.color);
    }
}
