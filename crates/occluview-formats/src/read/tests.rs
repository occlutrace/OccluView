//! Tests for file-reading entry points, limits and import batching.

use std::path::{Path, PathBuf};

use super::*;
use crate::scene_import_memory_budget_bytes;

pub(crate) fn one_triangle_binary_stl() -> Vec<u8> {
    one_triangle_binary_stl_with_x_offset(0.0)
}

fn one_triangle_binary_stl_with_x_offset(x_offset: f32) -> Vec<u8> {
    let tri: [f32; 12] = [
        0.0,
        0.0,
        1.0,
        x_offset,
        0.0,
        0.0,
        x_offset + 1.0,
        0.0,
        0.0,
        x_offset,
        1.0,
        0.0,
    ];
    occluview_core::test_support::binary_stl(&[tri])
}

/// A sparse file of `len` bytes; reports the size without allocating.
fn sparse_file(directory: &Path, name: &str, len: u64) -> PathBuf {
    let path = directory.join(name);
    let file = std::fs::File::create(&path).expect("create");
    file.set_len(len).expect("set_len");
    path
}

#[test]
fn a_file_above_the_limit_is_refused_before_it_is_read() {
    let directory = tempfile::tempdir().expect("tempdir");
    let path = sparse_file(directory.path(), "huge.stl", 4096);

    // `FileBytes` has no `Debug` on purpose: a whole scan must not be printable.
    let Err(error) = read_file_bytes_with_limit(&path, 2048) else {
        panic!("a file above the limit must be refused");
    };

    match error {
        FormatError::TooLarge { bytes, limit } => {
            assert_eq!(bytes, 4096);
            assert_eq!(limit, 2048);
        }
        other => panic!("expected TooLarge, got {other:?}"),
    }
}

#[test]
fn a_file_exactly_at_the_limit_is_read() {
    let directory = tempfile::tempdir().expect("tempdir");
    let path = sparse_file(directory.path(), "exact.stl", 4096);

    let bytes = read_file_bytes_with_limit(&path, 4096).expect("read");

    assert_eq!(bytes.as_slice().len(), 4096);
    assert_eq!(bytes.extension(), "stl");
}

#[test]
fn read_file_parses_owned_bytes() {
    let bytes = one_triangle_binary_stl();
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("tri.stl");
    std::fs::write(&path, &bytes).expect("write");
    let mesh = read_file(&path).expect("read_file should parse");
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn file_bytes_remain_readable_after_source_is_truncated() {
    let bytes = one_triangle_binary_stl();
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("tri.stl");
    std::fs::write(&path, &bytes).expect("write source");

    let snapshot = read_file_bytes(&path).expect("read source");
    std::fs::write(&path, []).expect("truncate source");

    assert_eq!(snapshot.as_slice(), bytes.as_slice());
    assert_eq!(
        snapshot
            .dispatch()
            .expect("parse snapshot")
            .triangle_count(),
        1
    );
}

#[test]
fn read_file_bytes_returns_extension_and_contents() {
    let bytes = one_triangle_binary_stl();
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("tri.STL");
    std::fs::write(&path, &bytes).expect("write");

    let file_bytes = read_file_bytes(&path).expect("read file bytes");

    assert_eq!(file_bytes.extension(), "stl");
    assert_eq!(file_bytes.as_slice(), bytes.as_slice());
}

#[test]
fn read_file_bytes_dispatches_with_its_extension() {
    let bytes = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("tri.obj");
    std::fs::write(&path, bytes).expect("write");

    let file_bytes = read_file_bytes(&path).expect("read file bytes");
    let mesh = file_bytes.dispatch().expect("dispatch file bytes");

    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn read_file_missing_extension_is_unsupported() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("noext");
    std::fs::write(&path, b"x").expect("write");
    assert!(matches!(read_file(&path), Err(FormatError::Unsupported)));
}

#[test]
fn read_file_bytes_missing_extension_is_unsupported() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("noext");
    std::fs::write(&path, b"x").expect("write");
    assert!(matches!(
        read_file_bytes(&path),
        Err(FormatError::Unsupported)
    ));
}

#[test]
fn read_files_preserves_input_layer_order() {
    let dir = tempfile::tempdir().expect("tempdir");
    let first = dir.path().join("first.stl");
    let second = dir.path().join("second.stl");
    std::fs::write(&first, one_triangle_binary_stl_with_x_offset(0.0)).expect("write first");
    std::fs::write(&second, one_triangle_binary_stl_with_x_offset(10.0)).expect("write second");

    let scene = read_files(&[first, second]).expect("read files");

    assert_eq!(scene.meshes().len(), 2);
    assert_eq!(scene.meshes()[0].mesh.bbox_uncached().min.x, 0.0);
    assert_eq!(scene.meshes()[1].mesh.bbox_uncached().min.x, 10.0);
}

#[test]
fn read_files_single_path_returns_one_mesh_scene() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("single.stl");
    std::fs::write(&path, one_triangle_binary_stl()).expect("write");

    let scene = read_files(&[path]).expect("read files");

    assert_eq!(scene.meshes().len(), 1);
    assert_eq!(scene.meshes()[0].mesh.triangle_count(), 1);
}

#[test]
fn read_files_reports_the_path_whose_bytes_fail_to_parse() {
    let dir = tempfile::tempdir().expect("tempdir");
    let good = dir.path().join("good.stl");
    let bad = dir.path().join("bad.stl");
    std::fs::write(&good, one_triangle_binary_stl()).expect("write good");
    std::fs::write(&bad, [0_u8; 10]).expect("write bad");

    let Err((path, error)) = read_files(&[good, bad.clone()]) else {
        panic!("a 10-byte STL must not parse");
    };

    assert_eq!(path, bad);
    assert!(matches!(error, FormatError::Truncated { got: 10, .. }));
}

#[test]
fn scene_admission_includes_memory_retained_by_existing_layers() {
    let directory = tempfile::tempdir().expect("tempdir");
    let path = directory.path().join("tri.stl");
    std::fs::write(&path, one_triangle_binary_stl()).expect("write STL");

    let error = read_files_with_memory_budget(
        std::slice::from_ref(&path),
        scene_import_memory_budget_bytes() - 1,
    )
    .expect_err("the existing scene and source buffer exceed the budget");

    assert!(matches!(error.1, FormatError::MemoryBudgetExceeded { .. }));
}

#[test]
fn two_tiny_ply_files_with_embedded_textures_and_no_sidecar_load() {
    // 1x1 opaque red PNG; no image file exists beside either PLY.
    const RED_PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==";
    let ply = format!(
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
    let directory = tempfile::tempdir().expect("tempdir");
    let first = directory.path().join("first.ply");
    let second = directory.path().join("second.ply");
    std::fs::write(&first, ply.as_bytes()).expect("write first");
    std::fs::write(&second, ply.as_bytes()).expect("write second");
    assert!(!directory.path().join("first.png").exists());
    assert!(!directory.path().join("second.png").exists());

    let scene =
        read_files(&[first, second]).expect("a pair of tiny embedded-texture PLYs must load");

    assert_eq!(scene.meshes().len(), 2);
    for entry in scene.meshes() {
        assert_eq!(entry.mesh.vertices().len(), 3);
        assert!(entry.mesh.texture().is_some(), "the embedded PNG decodes");
    }
}

#[test]
fn read_files_with_no_paths_returns_an_empty_scene() {
    let scene = read_files(&[]).expect("an empty file list is accepted");
    assert!(scene.meshes().is_empty());
}

#[cfg(unix)]
#[test]
fn a_named_pipe_is_refused_without_blocking_a_file_read() {
    let directory = tempfile::tempdir().expect("tempdir");
    let path = directory.path().join("pipe.stl");
    let made = std::process::Command::new("mkfifo")
        .arg(&path)
        .status()
        .expect("mkfifo is available on Unix");
    assert!(made.success(), "mkfifo creates the named pipe");

    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let reader_path = path.clone();
    std::thread::spawn(move || {
        drop(done_tx.send(read_file_bytes(&reader_path)));
    });
    let result = done_rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("a named pipe must not block the reader");
    assert!(
        matches!(
            result,
            Err(FormatError::Io(ref error))
                if error.kind() == std::io::ErrorKind::InvalidInput
        ),
        "a named pipe must be refused with InvalidInput"
    );
}
