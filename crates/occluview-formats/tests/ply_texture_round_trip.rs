//! A textured PLY export bakes color into per-vertex RGBA.

#![allow(
    clippy::expect_used,
    reason = "round-trip tests assert fixture parsing with explicit expectations"
)]

use occluview_core::{Mesh, MeshTexture, Vertex};
use occluview_formats::dispatch::dispatch_by_extension;
use occluview_formats::{
    write_mesh_to_new_file, write_textured_glb, MeshWriteFormat, MeshWriteOptions,
};

fn entries(directory: &std::path::Path) -> std::io::Result<Vec<String>> {
    std::fs::read_dir(directory)?
        .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
        .collect()
}

/// A quad whose four UVs land on four different texels.
fn textured_mesh() -> Mesh {
    let mut mesh = Mesh::new(
        Some("arch".to_string()),
        vec![
            Vertex::at(glam::Vec3::new(0.0, 0.0, 0.0)).with_uv([0.25, 0.25]),
            Vertex::at(glam::Vec3::new(1.0, 0.0, 0.0)).with_uv([0.75, 0.25]),
            Vertex::at(glam::Vec3::new(1.0, 1.0, 0.0)).with_uv([0.75, 0.75]),
            Vertex::at(glam::Vec3::new(0.0, 1.0, 0.0)).with_uv([0.25, 0.75]),
        ],
        vec![0, 1, 2, 0, 2, 3],
    )
    .expect("a quad mesh");
    mesh.set_texture(MeshTexture::new(
        2,
        2,
        vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
        ],
    ));
    mesh
}

#[test]
fn a_textured_glb_exported_as_ply_carries_its_colour() -> Result<(), Box<dyn std::error::Error>> {
    let source = textured_mesh();
    let glb = write_textured_glb(&source)?;
    let imported = dispatch_by_extension("glb", &glb)?;
    assert!(
        imported.texture().is_some(),
        "the GLB round trip must keep the texture before the PLY is involved"
    );
    assert!(imported.has_uvs(), "and its coordinates");

    let directory = tempfile::tempdir()?;
    let export = directory.path().join("arch-edited.ply");

    let report = write_mesh_to_new_file(
        &export,
        &imported,
        MeshWriteFormat::PlyBinaryLittleEndian,
        MeshWriteOptions::default(),
    )?;
    assert!(
        !report
            .warnings
            .contains(&occluview_formats::MeshWriteWarning::TextureImageNotWritten),
        "the colour was written: {:?}",
        report.warnings
    );

    let entries = entries(directory.path())?;
    assert_eq!(
        entries,
        vec!["arch-edited.ply".to_string()],
        "an export must leave exactly one file behind, found {entries:?}"
    );
    let bytes = std::fs::read(&export)?;
    let header_end = bytes
        .windows(b"end_header\n".len())
        .position(|window| window == b"end_header\n")
        .expect("a header terminator");
    let header = String::from_utf8_lossy(&bytes[..header_end]);
    assert!(
        !header.contains("TextureFile"),
        "nothing is written beside the export, so the header must name nothing:\n{header}"
    );
    assert!(
        !header.contains("OccluViewTexture"),
        "no image may be encoded into the header:\n{header}"
    );
    assert!(
        header.contains(
            "property uchar red\nproperty uchar green\nproperty uchar blue\nproperty uchar alpha\n"
        ),
        "the colour must be per vertex, the way a scanner writes it:\n{header}"
    );

    let reopened = dispatch_by_extension("ply", &bytes)?;
    assert!(reopened.has_vertex_colors(), "the colour came back");
    assert!(
        reopened.texture().is_none(),
        "no phantom image is attached to the reopened mesh"
    );
    // The export writes no image, so UVs would be dangling and are omitted.
    assert!(
        !header.contains("property float s"),
        "no dangling coordinates are written:\n{header}"
    );
    assert_eq!(reopened.vertices()[0].color, [255, 0, 0, 255]);
    assert_eq!(reopened.vertices()[1].color, [0, 255, 0, 255]);
    assert_eq!(reopened.vertices()[2].color, [255, 255, 0, 255]);
    assert_eq!(reopened.vertices()[3].color, [0, 0, 255, 255]);

    Ok(())
}

#[test]
fn an_untextured_export_writes_one_file_and_reports_no_loss(
) -> Result<(), Box<dyn std::error::Error>> {
    let mesh = Mesh::new(
        Some("plain".to_string()),
        vec![
            Vertex::at(glam::Vec3::new(0.0, 0.0, 0.0)),
            Vertex::at(glam::Vec3::new(1.0, 0.0, 0.0)),
            Vertex::at(glam::Vec3::new(0.0, 1.0, 0.0)),
        ],
        vec![0, 1, 2],
    )?;
    let directory = tempfile::tempdir()?;
    let export = directory.path().join("plain.ply");

    let report = write_mesh_to_new_file(
        &export,
        &mesh,
        MeshWriteFormat::PlyBinaryLittleEndian,
        MeshWriteOptions::default(),
    )?;

    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let entries = entries(directory.path())?;
    assert_eq!(
        entries,
        vec!["plain.ply".to_string()],
        "a mesh without a texture must not leave anything behind"
    );

    Ok(())
}
