use super::*;

/// An unknown declared texture format is not decoded on a guess.
#[test]
fn a_payload_with_an_unknown_format_is_not_decoded() {
    let header = "ply\nformat ascii 1.0\n\
             comment OccluViewTextureFormat webp\n\
             comment OccluViewTextureBase64 aGVsbG8=\n\
             element vertex 3\n\
             property float x\nproperty float y\nproperty float z\n\
             property float s\nproperty float t\n\
             end_header\n0 0 0 0 1\n1 0 0 1 1\n0 1 0 0 0\n";
    let mesh = crate::ply::read(header.as_bytes()).expect("the mesh still reads");
    assert!(
        mesh.texture().is_none(),
        "an unknown payload is not decoded"
    );
}
use crate::write::MeshWriteWarning;

/// A textured export follows the scanner convention: colour on the
/// vertices, one file, and no encoded image in the header.
#[test]
fn an_exported_ply_carries_its_colour_on_the_vertices() {
    use occluview_core::{MeshTexture, Vertex};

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
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
        ],
    ));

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
    let header_end = bytes
        .windows(b"end_header\n".len())
        .position(|window| window == b"end_header\n")
        .expect("end header");
    let header = String::from_utf8_lossy(&bytes[..header_end]);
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

/// A PLY an earlier release wrote with an encoded image in its header still
/// opens with that image: dropping the writer must not strand those files.
#[test]
fn a_legacy_embedded_ply_header_still_decodes_to_its_image() {
    // A 1x1 opaque red PNG, the form the legacy writer embedded.
    const RED_PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==";
    let header = format!(
        "ply\nformat ascii 1.0\n\
             comment OccluViewTextureFormat png\n\
             comment OccluViewTextureWidth 1\n\
             comment OccluViewTextureHeight 1\n\
             comment OccluViewTextureBase64 {RED_PNG}\n\
             element vertex 3\n\
             property float x\nproperty float y\nproperty float z\n\
             property float s\nproperty float t\n\
             end_header\n0 0 0 0 1\n1 0 0 1 1\n0 1 0 0 0\n"
    );
    let mesh = crate::ply::read(header.as_bytes()).expect("the legacy file still reads");
    let texture = mesh.texture().expect("the legacy image decodes");
    assert_eq!((texture.width, texture.height), (1, 1));
    assert_eq!(texture.rgba, vec![255, 0, 0, 255]);
}
