use super::*;
use std::path::{Path, PathBuf};

/// A minimal valid binary STL: 1 triangle in the XY plane, normal +Z.
pub(crate) fn one_triangle_binary_stl() -> Vec<u8> {
    one_triangle_binary_stl_with_x_offset(0.0)
}

fn one_triangle_binary_stl_with_x_offset(x_offset: f32) -> Vec<u8> {
    let tri: [f32; 12] = [
        0.0,
        0.0,
        1.0, // normal
        x_offset,
        0.0,
        0.0, // v0
        x_offset + 1.0,
        0.0,
        0.0, // v1
        x_offset,
        1.0,
        0.0, // v2
    ];
    occluview_core::test_support::binary_stl(&[tri])
}

/// A sparse file of the requested length: instant, and it still reports
/// the size that a real oversized file would.
fn sparse_file(directory: &Path, name: &str, len: u64) -> PathBuf {
    let path = directory.join(name);
    let file = std::fs::File::create(&path).expect("create");
    file.set_len(len).expect("set_len");
    path
}

fn tempdir() -> PathBuf {
    let base = std::env::temp_dir().join(format!(
        "occluview-dispatch-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&base).expect("temp dir");
    base
}

#[test]
fn a_file_above_the_limit_is_refused_before_it_is_read() {
    let directory = tempdir();
    let path = sparse_file(&directory, "huge.stl", 4096);

    // `FileBytes` has no `Debug` on purpose: a byte buffer that can hold a
    // whole scan must not be printable by accident.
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
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_file_exactly_at_the_limit_is_read() {
    let directory = tempdir();
    let path = sparse_file(&directory, "exact.stl", 4096);

    let bytes = read_file_bytes_with_limit(&path, 4096).expect("read");

    assert_eq!(bytes.as_slice().len(), 4096);
    assert_eq!(bytes.extension(), "stl");
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn files_are_batched_by_byte_budget_and_parallelism() {
    // Two at a time, and never more bytes than the budget in flight.
    assert_eq!(import_batches(&[1, 1, 1], 1024, 2), vec![0..2, 2..3]);
    assert_eq!(import_batches(&[600, 600, 1], 1024, 4), vec![0..1, 1..3]);
    // A file larger than the budget parses alone rather than being dropped:
    // the per-file limit is what decides whether it may be read at all.
    assert_eq!(import_batches(&[4096, 1], 1024, 4), vec![0..1, 1..2]);
    // Exactly filling the budget keeps the batch together.
    assert_eq!(import_batches(&[512, 512], 1024, 4), vec![0..2]);
    assert_eq!(import_batches(&[512, 513], 1024, 4), vec![0..1, 1..2]);
    assert!(import_batches(&[], 1024, 2).is_empty());
    assert_eq!(import_batches(&[1], 1024, 2), vec![0..1]);
}

#[test]
fn read_file_parses_owned_bytes() {
    // Write a minimal binary STL and parse the owned snapshot.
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
    let bytes = one_triangle_binary_stl();
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("tri.stl");
    std::fs::write(&path, &bytes).expect("write");

    let file_bytes = read_file_bytes(&path).expect("read file bytes");
    let mesh = file_bytes.dispatch().expect("dispatch file bytes");

    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn read_file_missing_extension_is_unsupported() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("noext");
    std::fs::write(&path, b"x").expect("write");
    assert!(matches!(
        read_file(&path),
        Err(FormatError::Unsupported { .. })
    ));
}

#[test]
fn read_file_bytes_missing_extension_is_unsupported() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("noext");
    std::fs::write(&path, b"x").expect("write");
    assert!(matches!(
        read_file_bytes(&path),
        Err(FormatError::Unsupported { .. })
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
