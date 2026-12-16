//! Tests for export file creation, overwrite and cleanup semantics.

use tempfile::NamedTempFile;

use occluview_core::test_support::colored_uv_triangle_mesh;
use occluview_core::{Mesh, Vertex};

use super::*;
use crate::write::write_mesh;

#[test]
fn overwrite_semantics_truncate_existing_file() {
    let mesh = colored_uv_triangle_mesh(Some("sample")).expect("sample mesh");
    let directory = tempfile::tempdir().expect("temp directory");
    let destination = directory.path().join("scan.obj");
    std::fs::write(&destination, b"stale bytes").expect("seed file");

    let report = write_mesh_overwrite(
        &destination,
        &mesh,
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    )
    .expect("overwrite");

    assert_eq!(report.format, MeshWriteFormat::Obj);
    let bytes = std::fs::read(&destination).expect("read back");
    assert!(!bytes.starts_with(b"stale bytes"));
}

#[test]
fn overwrite_commits_a_complete_file_without_leaving_a_sibling_temp() {
    let mesh = colored_uv_triangle_mesh(Some("sample")).expect("sample mesh");
    let directory = tempfile::tempdir().expect("temp directory");
    let destination = directory.path().join("scan.obj");
    std::fs::write(&destination, b"previous export").expect("seed file");

    write_mesh_overwrite(
        &destination,
        &mesh,
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    )
    .expect("overwrite");

    let bytes = std::fs::read(&destination).expect("read complete export");
    assert!(bytes.starts_with(b"o sample\n"));
    assert!(!bytes.starts_with(b"previous export"));
    assert!(
        std::fs::read_dir(directory.path())
            .expect("read directory")
            .filter_map(Result::ok)
            .all(|entry| { !entry.file_name().to_string_lossy().contains(".occluview-") })
    );
}

#[test]
fn new_file_publishes_only_the_complete_export() {
    let mesh = colored_uv_triangle_mesh(Some("sample")).expect("sample mesh");
    let directory = tempfile::tempdir().expect("temp directory");
    let destination = directory.path().join("scan.obj");

    let report = write_mesh_to_new_file(
        &destination,
        &mesh,
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    )
    .expect("new export");

    assert_eq!(report.format, MeshWriteFormat::Obj);
    assert!(
        std::fs::read(&destination)
            .expect("read complete export")
            .starts_with(b"o sample\n")
    );
    assert!(
        std::fs::read_dir(directory.path())
            .expect("read directory")
            .filter_map(Result::ok)
            .all(|entry| { !entry.file_name().to_string_lossy().contains(".occluview-") })
    );
}

#[test]
fn new_file_collision_leaves_the_existing_export_and_no_temp_behind() {
    let mesh = colored_uv_triangle_mesh(Some("sample")).expect("sample mesh");
    let directory = tempfile::tempdir().expect("temp directory");
    let destination = directory.path().join("scan.obj");
    let seed = b"operator export already exists";
    std::fs::write(&destination, seed).expect("seed destination");

    let result = write_mesh_to_new_file(
        &destination,
        &mesh,
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    );

    let error = result.expect_err("create-new export must reject collisions");
    // Batch retry keys on `AlreadyExists`; Windows raises it inside `MoveFileExW`.
    assert!(
        matches!(
            &error,
            FormatError::Io(io) if io.kind() == std::io::ErrorKind::AlreadyExists
        ),
        "a create-new collision must be classified for retry, got {error:?}"
    );
    assert_eq!(std::fs::read(&destination).expect("read seed"), seed);
    assert!(
        std::fs::read_dir(directory.path())
            .expect("read directory")
            .filter_map(Result::ok)
            .all(|entry| { !entry.file_name().to_string_lossy().contains(".occluview-") })
    );
}

#[cfg(unix)]
#[test]
fn a_new_file_export_does_not_follow_an_existing_symlink() {
    use std::os::unix::fs::symlink;

    let directory = tempfile::tempdir().expect("temp directory");
    let target = directory.path().join("archive.obj");
    let link = directory.path().join("case.obj");
    std::fs::write(&target, b"archive").expect("seed target");
    symlink(&target, &link).expect("create symlink");
    let mesh = colored_uv_triangle_mesh(Some("sample")).expect("mesh");

    let error = write_mesh_to_new_file(
        &link,
        &mesh,
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    )
    .expect_err("a create-new export must not follow an existing symlink");

    assert!(
        matches!(
            &error,
            FormatError::Io(io) if io.kind() == std::io::ErrorKind::AlreadyExists
        ),
        "a create-new collision must be classified for retry, got {error:?}"
    );
    assert_eq!(
        std::fs::read(&target).expect("read target"),
        b"archive",
        "the file the link points at must not receive the export"
    );
    assert!(
        std::fs::symlink_metadata(&link)
            .expect("link metadata")
            .file_type()
            .is_symlink(),
        "the existing link must survive the export"
    );
}

// A rename would replace the link and leave the archive copy stale.
#[cfg(unix)]
#[test]
fn overwriting_a_symlink_updates_its_target_and_keeps_the_link() {
    use std::os::unix::fs::symlink;

    let directory = tempfile::tempdir().expect("temp directory");
    let target = directory.path().join("archive.obj");
    let link = directory.path().join("case.obj");
    std::fs::write(&target, b"previous scan").expect("seed target");
    symlink(&target, &link).expect("create symlink");

    let mesh = colored_uv_triangle_mesh(Some("sample")).expect("sample mesh");
    write_mesh_overwrite(
        &link,
        &mesh,
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    )
    .expect("overwrite through the link");

    assert!(
        std::fs::symlink_metadata(&link)
            .expect("link metadata")
            .file_type()
            .is_symlink(),
        "the operator's link must survive the export"
    );
    assert!(
        std::fs::read(&target)
            .expect("read target")
            .starts_with(b"o sample\n"),
        "the file the link points at must receive the new export"
    );
    assert!(
        std::fs::read_dir(directory.path())
            .expect("read directory")
            .filter_map(Result::ok)
            .all(|entry| !entry.file_name().to_string_lossy().contains(".occluview-")),
        "a published overwrite leaves no temporary behind"
    );
}

#[cfg(unix)]
#[test]
fn an_unresolvable_link_chain_fails_instead_of_replacing_the_link() {
    use std::os::unix::fs::symlink;

    let directory = tempfile::tempdir().expect("temp directory");
    let first = directory.path().join("a.obj");
    let second = directory.path().join("b.obj");
    symlink(&second, &first).expect("first link");
    symlink(&first, &second).expect("closing the loop");

    let error =
        resolve_overwrite_destination(&first).expect_err("a link loop must not resolve to a file");
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);

    let mesh = colored_uv_triangle_mesh(Some("sample")).expect("sample mesh");
    let outcome = write_mesh_overwrite(
        &first,
        &mesh,
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    );
    assert!(
        outcome.is_err(),
        "exporting onto an unresolvable link must fail, not report success"
    );
    assert!(
        std::fs::symlink_metadata(&first)
            .expect("link metadata")
            .file_type()
            .is_symlink(),
        "a failed export must leave the link alone"
    );
}

#[test]
fn a_rejected_export_leaves_the_destination_untouched() {
    // An STL export over an existing scan must fail before the file is truncated.
    let file = NamedTempFile::new().expect("temp file");
    let seed = b"an existing scan the operator still needs";
    std::fs::write(file.path(), seed).expect("seed destination");

    let cloud = Mesh::point_cloud(
        Some("cloud".to_string()),
        vec![Vertex::at(glam::Vec3::new(0.0, 0.0, 0.0))],
    );
    let result = write_mesh_overwrite(
        file.path(),
        &cloud,
        MeshWriteFormat::StlBinary,
        MeshWriteOptions::default(),
    );

    assert!(result.is_err(), "STL cannot represent a point cloud");
    let after = std::fs::read(file.path()).expect("read back");
    assert_eq!(
        after, seed,
        "a failed export must leave the destination exactly as it found it"
    );
}

#[test]
fn an_empty_mesh_is_rejected_before_touching_the_destination() {
    let file = NamedTempFile::new().expect("temp file");
    let seed = b"previous export";
    std::fs::write(file.path(), seed).expect("seed destination");

    let result = write_mesh_overwrite(
        file.path(),
        &Mesh::empty(),
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    );

    assert!(result.is_err(), "an empty placeholder is not an export");
    assert_eq!(std::fs::read(file.path()).expect("read destination"), seed);
}

#[test]
fn a_non_finite_position_is_rejected_before_touching_the_destination() {
    let file = NamedTempFile::new().expect("temp file");
    let seed = b"previous export";
    std::fs::write(file.path(), seed).expect("seed destination");
    let mesh = Mesh::new(
        Some("bad".to_owned()),
        vec![
            Vertex::at(glam::Vec3::new(f32::NAN, 0.0, 0.0)),
            Vertex::at(glam::Vec3::new(1.0, 0.0, 0.0)),
            Vertex::at(glam::Vec3::new(0.0, 1.0, 0.0)),
        ],
        vec![0, 1, 2],
    )
    .expect("shape is valid even though its payload is not");

    let result = write_mesh_overwrite(
        file.path(),
        &mesh,
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    );

    assert!(result.is_err(), "non-finite positions are not exportable");
    assert_eq!(std::fs::read(file.path()).expect("read destination"), seed);
}

#[test]
fn a_non_finite_normal_is_rejected_by_an_obj_export() {
    let file = NamedTempFile::new().expect("temp file");
    let seed = b"previous export";
    std::fs::write(file.path(), seed).expect("seed destination");
    let mesh = Mesh::new_for_preview(
        Some("bad".to_owned()),
        vec![
            Vertex::at(glam::Vec3::ZERO).with_normal(glam::Vec3::Z),
            Vertex::at(glam::Vec3::X).with_normal(glam::Vec3::new(f32::NAN, 0.0, 1.0)),
            Vertex::at(glam::Vec3::Y),
        ],
        vec![0, 1, 2],
    )
    .expect("shape is valid even though its normals are not");

    let result = write_mesh_overwrite(
        file.path(),
        &mesh,
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    );

    assert!(result.is_err(), "non-finite normals are not exportable");
    assert_eq!(std::fs::read(file.path()).expect("read destination"), seed);
}

#[test]
fn a_non_finite_texture_coordinate_is_rejected_by_an_obj_export() {
    let file = NamedTempFile::new().expect("temp file");
    let seed = b"previous export";
    std::fs::write(file.path(), seed).expect("seed destination");
    let mesh = Mesh::new_for_preview(
        Some("bad".to_owned()),
        vec![
            Vertex::at(glam::Vec3::ZERO)
                .with_normal(glam::Vec3::Z)
                .with_uv([f32::NAN, 0.0]),
            Vertex::at(glam::Vec3::X)
                .with_normal(glam::Vec3::Z)
                .with_uv([0.0, 0.0]),
            Vertex::at(glam::Vec3::Y)
                .with_normal(glam::Vec3::Z)
                .with_uv([0.0, 1.0]),
        ],
        vec![0, 1, 2],
    )
    .expect("shape is valid even though its coordinates are not");

    let result = write_mesh_overwrite(
        file.path(),
        &mesh,
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    );

    assert!(
        result.is_err(),
        "non-finite texture coordinates are not exportable"
    );
    assert_eq!(std::fs::read(file.path()).expect("read destination"), seed);
}

#[test]
fn a_point_cloud_still_writes_where_the_format_supports_it() {
    let directory = tempfile::tempdir().expect("temp directory");
    let destination = directory.path().join("cloud.ply");
    let cloud = Mesh::point_cloud(
        Some("cloud".to_string()),
        vec![Vertex::at(glam::Vec3::new(0.0, 0.0, 0.0))],
    );

    let report = write_mesh_overwrite(
        &destination,
        &cloud,
        MeshWriteFormat::PlyBinaryLittleEndian,
        MeshWriteOptions::default(),
    )
    .expect("PLY carries point clouds");

    assert_eq!(report.format, MeshWriteFormat::PlyBinaryLittleEndian);
    assert!(!std::fs::read(&destination).expect("read back").is_empty());
}

#[test]
fn public_sink_entry_point_rejects_an_empty_mesh_before_writing() {
    let mut bytes = Vec::from(b"prefix".as_slice());

    let result = write_mesh(
        &mut bytes,
        &Mesh::empty(),
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    );

    assert!(result.is_err(), "an empty mesh is not an export");
    assert_eq!(bytes, b"prefix");
}

// STL writes facet normals and positions; vertex normals and UVs never reach the file.
#[test]
fn stl_export_ignores_payloads_it_does_not_write() {
    let mesh = Mesh::new_for_preview(
        None,
        vec![
            Vertex::at(glam::Vec3::ZERO)
                .with_normal(glam::Vec3::Z)
                .with_uv([f32::NAN, 0.0]),
            Vertex::at(glam::Vec3::X).with_normal(glam::Vec3::new(f32::NAN, 0.0, 1.0)),
            Vertex::at(glam::Vec3::Y),
        ],
        vec![0, 1, 2],
    )
    .expect("shape is valid even though its payloads are not");

    let mut bytes = Vec::new();
    let report = write_mesh(
        &mut bytes,
        &mesh,
        MeshWriteFormat::StlBinary,
        MeshWriteOptions::default(),
    )
    .expect("STL can represent positions without normals or UVs");

    assert_eq!(report.triangles, 1);
    assert_eq!(bytes.len(), 80 + 4 + 50);
}

#[cfg(unix)]
#[test]
fn overwriting_preserves_the_destination_file_mode() {
    use std::os::unix::fs::PermissionsExt;

    let mesh = colored_uv_triangle_mesh(Some("sample")).expect("sample mesh");
    let directory = tempfile::tempdir().expect("temp directory");
    let destination = directory.path().join("scan.obj");
    std::fs::write(&destination, b"previous export").expect("seed file");
    std::fs::set_permissions(&destination, std::fs::Permissions::from_mode(0o604))
        .expect("seed mode");

    write_mesh_overwrite(
        &destination,
        &mesh,
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    )
    .expect("overwrite");

    assert_eq!(
        std::fs::metadata(&destination)
            .expect("destination metadata")
            .permissions()
            .mode()
            & 0o777,
        0o604
    );
}

#[test]
fn obj_export_accepts_non_finite_payloads_the_options_exclude() {
    let mesh = Mesh::new_for_preview(
        Some("bad".to_owned()),
        vec![
            Vertex::at(glam::Vec3::ZERO)
                .with_normal(glam::Vec3::new(f32::NAN, 0.0, 1.0))
                .with_uv([f32::NAN, 0.0]),
            Vertex::at(glam::Vec3::X)
                .with_normal(glam::Vec3::Z)
                .with_uv([0.0, 0.0]),
            Vertex::at(glam::Vec3::Y)
                .with_normal(glam::Vec3::Z)
                .with_uv([0.0, 1.0]),
        ],
        vec![0, 1, 2],
    )
    .expect("shape is valid even though its payloads are not");
    let options = MeshWriteOptions::default()
        .with_normals(false)
        .with_uvs(false);
    let mut bytes = Vec::new();
    let report = write_mesh(&mut bytes, &mesh, MeshWriteFormat::Obj, options)
        .expect("excluded payloads must not block an OBJ export");
    assert_eq!(report.triangles, 1);
    let text = std::str::from_utf8(&bytes).expect("obj text");
    assert!(!text.contains("vn "), "no normals are written:\n{text}");
    assert!(!text.contains("vt "), "no coordinates are written:\n{text}");
}

#[test]
fn a_rejected_new_file_export_creates_nothing() {
    let directory = tempfile::tempdir().expect("temp directory");
    let destination = directory.path().join("empty.obj");

    let result = write_mesh_to_new_file(
        &destination,
        &Mesh::empty(),
        MeshWriteFormat::Obj,
        MeshWriteOptions::default(),
    );

    assert!(result.is_err(), "an empty mesh is not an export");
    assert!(
        !destination.exists(),
        "a rejected export must not create the destination"
    );
    assert!(
        std::fs::read_dir(directory.path())
            .expect("read directory")
            .find_map(Result::ok)
            .is_none(),
        "a rejected export must leave no temporary behind"
    );
}
