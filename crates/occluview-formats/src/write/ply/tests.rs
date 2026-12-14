use occluview_core::{Mesh, MeshTexture, Vertex};

use crate::write::{MeshWriteWarning, write_mesh_to_new_file};
use super::*;

fn sample_point_cloud() -> Mesh {
    let mut mesh = Mesh::point_cloud(
        Some("cloud".to_string()),
        vec![
            Vertex::at(glam::Vec3::new(1.0, 2.0, 3.0))
                .with_normal(glam::Vec3::new(4.0, 5.0, 6.0))
                .with_color([11, 22, 33, 44])
                .with_uv([0.25, 0.75]),
        ],
    );
    mesh.set_texture(MeshTexture::new(1, 1, vec![9, 8, 7, 6]));
    mesh
}

/// A triangle whose UVs land on three distinct texels of a 2x2 atlas.
fn textured_triangle() -> Mesh {
    let mut mesh = Mesh::new(
        Some("arch".to_string()),
        vec![
            Vertex::at(glam::Vec3::ZERO).with_uv([0.25, 0.25]),
            Vertex::at(glam::Vec3::X).with_uv([0.75, 0.25]),
            Vertex::at(glam::Vec3::Y).with_uv([0.25, 0.75]),
        ],
        vec![0, 1, 2],
    )
    .expect("a triangle mesh");
    mesh.set_texture(MeshTexture::new(
        2,
        2,
        vec![
            255, 0, 0, 255,
            0, 255, 0, 255,
            0, 0, 255, 255,
            255, 255, 0, 255,
        ],
    ));
    mesh
}

fn header_terminator_offset(bytes: &[u8]) -> usize {
    bytes
        .windows(b"end_header\n".len())
        .position(|window| window == b"end_header\n")
        .expect("end header")
}

fn header_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(&bytes[..header_terminator_offset(bytes)]).into_owned()
}

/// A textured export bakes color into vertices and writes no image.
#[test]
fn a_scan_texture_is_baked_into_per_vertex_colour() {
    let mesh = textured_triangle();
    let mut bytes = Vec::new();
    let written = crate::write::write_mesh(
        &mut bytes,
        &mesh,
        MeshWriteFormat::PlyBinaryLittleEndian,
        MeshWriteOptions::default(),
    )
    .expect("write ply");

    assert!(
        !written
            .warnings
            .contains(&MeshWriteWarning::TextureImageNotWritten),
        "the colour was written: {:?}",
        written.warnings
    );
    let header = header_text(&bytes);
    assert!(
        header.contains("property uchar red\nproperty uchar green\nproperty uchar blue\nproperty uchar alpha\n"),
        "the colour is per vertex, the way a scanner writes it:\n{header}"
    );
    assert!(
        !header.contains("OccluViewTexture"),
        "no image may be encoded into the header:\n{header}"
    );
    assert!(
        !header.contains("TextureFile"),
        "nothing is written beside this file, so the header must not name an image"
    );
    // With the color baked, coordinates would point at no image.
    assert!(
        !header.contains("property float s"),
        "no coordinates are written once the colour is baked:\n{header}"
    );

    let read = crate::ply::read(&bytes).expect("read back the exported ply");
    assert!(read.has_vertex_colors(), "the colour came back on vertices");
    assert!(read.texture().is_none(), "no phantom image is attached");
    assert!(!read.has_uvs(), "no dangling coordinates are attached");
    assert_eq!(read.vertices()[0].color, [255, 0, 0, 255]);
    assert_eq!(read.vertices()[1].color, [0, 255, 0, 255]);
    assert_eq!(read.vertices()[2].color, [0, 0, 255, 255]);
}

#[test]
fn replacing_real_vertex_colours_with_the_atlas_is_reported() {
    let mut mesh = textured_triangle();
    let mut vertices = mesh.vertices().to_vec();
    vertices[0].color = [10, 20, 30, 255];
    vertices[1].color = [40, 50, 60, 255];
    vertices[2].color = [70, 80, 90, 255];
    mesh =
        Mesh::new(Some("arch".to_string()), vertices, vec![0, 1, 2]).expect("a triangle mesh");
    mesh.set_texture(MeshTexture::new(
        2,
        2,
        vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
        ],
    ));
    assert!(mesh.has_vertex_colors() && mesh.texture().is_some());

    let mut bytes = Vec::new();
    let written = crate::write::write_mesh(
        &mut bytes,
        &mesh,
        MeshWriteFormat::PlyBinaryLittleEndian,
        MeshWriteOptions::default(),
    )
    .expect("write ply");

    assert!(
        written
            .warnings
            .contains(&MeshWriteWarning::VertexColorsNotWritten),
        "the colours the atlas replaced must be reported: {:?}",
        written.warnings
    );
    let read = crate::ply::read(&bytes).expect("read back");
    assert_eq!(
        read.vertices()[0].color,
        [255, 0, 0, 255],
        "the atlas colour is what was written"
    );
}

#[test]
fn vertex_colours_alone_are_written_without_a_warning() {
    let mut mesh = textured_triangle();
    mesh.clear_texture();
    let mut vertices = mesh.vertices().to_vec();
    vertices[0].color = [10, 20, 30, 255];
    mesh =
        Mesh::new(Some("arch".to_string()), vertices, vec![0, 1, 2]).expect("a triangle mesh");
    assert!(mesh.has_vertex_colors() && mesh.texture().is_none());

    let mut bytes = Vec::new();
    let written = crate::write::write_mesh(
        &mut bytes,
        &mesh,
        MeshWriteFormat::PlyBinaryLittleEndian,
        MeshWriteOptions::default(),
    )
    .expect("write ply");

    assert!(
        !written
            .warnings
            .contains(&MeshWriteWarning::VertexColorsNotWritten),
        "nothing was lost: {:?}",
        written.warnings
    );
    let read = crate::ply::read(&bytes).expect("read back");
    assert_eq!(read.vertices()[0].color, [10, 20, 30, 255]);
}

#[test]
fn vertex_color_alpha_survives_a_ply_round_trip() {
    let mut mesh = textured_triangle();
    mesh.clear_texture();
    let mut vertices = mesh.vertices().to_vec();
    vertices[0].color = [10, 20, 30, 128];
    let mesh =
        Mesh::new(Some("arch".to_string()), vertices, vec![0, 1, 2]).expect("a triangle mesh");

    let mut bytes = Vec::new();
    let written = crate::write::write_mesh(
        &mut bytes,
        &mesh,
        MeshWriteFormat::PlyBinaryLittleEndian,
        MeshWriteOptions::default(),
    )
    .expect("write ply");

    assert!(
        !written
            .warnings
            .contains(&MeshWriteWarning::VertexColorsNotWritten),
        "alpha makes the color non-default, so it must be written: {:?}",
        written.warnings
    );
    let header = header_text(&bytes);
    assert!(
        header.contains("property uchar alpha\n"),
        "alpha is part of the vertex color:\n{header}"
    );
    let read = crate::ply::read(&bytes).expect("read back");
    assert_eq!(read.vertices()[0].color, [10, 20, 30, 128]);
}

#[test]
fn coordinates_survive_without_an_image() {
    let mut mesh = textured_triangle();
    mesh.clear_texture();
    let mut bytes = Vec::new();
    let written = crate::write::write_mesh(
        &mut bytes,
        &mesh,
        MeshWriteFormat::PlyBinaryLittleEndian,
        MeshWriteOptions::default(),
    )
    .expect("write ply");

    assert!(!written.warnings.contains(&MeshWriteWarning::UvsNotWritten));
    let header = header_text(&bytes);
    assert!(header.contains("property float s\nproperty float t\n"));
    assert!(!header.contains("texcoord"));

    let read = crate::ply::read(&bytes).expect("read back");
    assert!(read.has_uvs());
    assert_eq!(read.vertices()[2].uv, [0.25, 0.75]);
}

#[test]
fn preserves_vertex_color_bytes_and_reports_loss_warnings() {
    let mesh = sample_point_cloud();
    let mut bytes = Vec::new();
    let written = crate::write::write_mesh(
        &mut bytes,
        &mesh,
        MeshWriteFormat::PlyBinaryLittleEndian,
        MeshWriteOptions::default(),
    )
    .expect("write ply");

    assert_eq!(written.format, MeshWriteFormat::PlyBinaryLittleEndian);
    assert_eq!(written.vertices, 1);
    assert_eq!(written.triangles, 0);
    assert!(
        written
            .warnings
            .contains(&MeshWriteWarning::TextureImageNotWritten)
    );
    assert!(!written.warnings.contains(&MeshWriteWarning::UvsNotWritten));
    assert!(
        !written
            .warnings
            .contains(&MeshWriteWarning::VertexColorsNotWritten)
    );

    // Three position floats and three normal floats precede the first color byte.
    let color_offset = header_terminator_offset(&bytes) + b"end_header\n".len() + 24;
    assert_eq!(&bytes[color_offset..color_offset + 4], [11, 22, 33, 44]);
}

/// Sampling an image whose buffer disagrees with its size would index out of bounds and panic.
#[test]
fn an_image_whose_pixels_disagree_with_its_size_is_not_baked() {
    let mut mesh = textured_triangle();
    mesh.set_texture(MeshTexture {
        width: 4,
        height: 4,
        rgba: vec![0; 8],
    });

    let mut bytes = Vec::new();
    let written = crate::write::write_mesh(
        &mut bytes,
        &mesh,
        MeshWriteFormat::PlyBinaryLittleEndian,
        MeshWriteOptions::default(),
    )
    .expect("write ply");

    assert!(
        written
            .warnings
            .contains(&MeshWriteWarning::TextureImageNotWritten),
        "the operator has to be told the image was dropped"
    );
    let header = header_text(&bytes);
    assert!(
        !header.contains("OccluViewTexture"),
        "an unusable image must not be promised:\n{header}"
    );
    // Coordinates survive even though the image cannot travel.
    assert!(!written.warnings.contains(&MeshWriteWarning::UvsNotWritten));
    assert!(header.contains("property float s"));
}

/// Textured export: color on vertices, one file, no encoded image.
#[test]
fn an_exported_ply_carries_its_colour_on_the_vertices() {
    let mesh = textured_triangle();

    let directory = tempfile::tempdir().expect("temp directory");
    let path = directory.path().join("upper-edited.ply");
    let report = write_mesh_to_new_file(
        &path,
        &mesh,
        MeshWriteFormat::PlyBinaryLittleEndian,
        MeshWriteOptions::default(),
    )
    .expect("write the export");

    assert!(
        !report
            .warnings
            .contains(&MeshWriteWarning::TextureImageNotWritten),
        "the colour was written: {:?}",
        report.warnings
    );
    let entries: Vec<String> = std::fs::read_dir(directory.path())
        .expect("read the folder")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        entries,
        vec!["upper-edited.ply".to_string()],
        "an export must leave exactly one file behind, found {entries:?}"
    );

    let bytes = std::fs::read(&path).expect("the exported ply");
    let header = header_text(&bytes);
    assert!(
        !header.contains("TextureFile"),
        "no image sits beside this file, so nothing may name one:\n{header}"
    );
    assert!(
        !header.contains("OccluViewTexture"),
        "no image may be encoded into the header:\n{header}"
    );
    assert!(
        header.contains(
            "property uchar red\nproperty uchar green\nproperty uchar blue\nproperty uchar alpha\n"
        ),
        "the colour is per vertex:\n{header}"
    );

    let read = crate::ply::read(&bytes).expect("read the export back");
    assert!(read.has_vertex_colors(), "the colour came back");
    assert!(read.texture().is_none(), "no phantom image is attached");
    assert_eq!(read.vertices()[0].color, [255, 0, 0, 255]);
    assert_eq!(read.vertices()[1].color, [0, 255, 0, 255]);
    assert_eq!(read.vertices()[2].color, [0, 0, 255, 255]);
}

#[test]
fn ply_header_omits_payloads_the_options_exclude() {
    let mesh = sample_point_cloud();
    let options = MeshWriteOptions {
        include_normals: false,
        include_vertex_colors: false,
        include_uvs: false,
        include_texture: false,
        ..MeshWriteOptions::default()
    };
    let mut bytes = Vec::new();
    let written = crate::write::write_mesh(
        &mut bytes,
        &mesh,
        MeshWriteFormat::PlyBinaryLittleEndian,
        options,
    )
    .expect("write ply");
    let header = header_text(&bytes);
    assert!(
        !header.contains("property float nx"),
        "no normals are written:\n{header}"
    );
    assert!(
        !header.contains("property uchar red"),
        "no colours are written:\n{header}"
    );
    assert!(
        !header.contains("property float s"),
        "no coordinates are written:\n{header}"
    );
    for warning in [
        MeshWriteWarning::VertexColorsNotWritten,
        MeshWriteWarning::UvsNotWritten,
        MeshWriteWarning::TextureImageNotWritten,
    ] {
        assert!(
            written.warnings.contains(&warning),
            "{warning:?} must be reported: {:?}",
            written.warnings
        );
    }
}

#[test]
fn a_point_cloud_ply_round_trips_without_a_face_element() {
    let mesh = sample_point_cloud();
    let mut bytes = Vec::new();
    crate::write::write_mesh(
        &mut bytes,
        &mesh,
        MeshWriteFormat::PlyBinaryLittleEndian,
        MeshWriteOptions::default(),
    )
    .expect("write ply");
    let header = header_text(&bytes);
    assert!(
        !header.contains("element face"),
        "a point cloud has no faces to declare:\n{header}"
    );
    let read = crate::ply::read(&bytes).expect("read back");
    assert!(read.is_point_cloud());
    assert_eq!(read.vertices().len(), 1);
    assert_eq!(read.vertices()[0].position, [1.0, 2.0, 3.0]);
    assert_eq!(read.vertices()[0].color, [11, 22, 33, 44]);
    assert_eq!(read.vertices()[0].uv, [0.25, 0.75]);
}
