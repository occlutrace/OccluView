use super::{import_batches, read_files_with_memory_budget};
use crate::error::FormatError;

#[test]
fn files_are_batched_by_byte_budget_and_parallelism() {
    assert_eq!(import_batches(&[1, 1, 1], 1024, 2), vec![0..2, 2..3]);
    assert_eq!(import_batches(&[600, 600, 1], 1024, 4), vec![0..1, 1..3]);
    assert_eq!(import_batches(&[4096, 1], 1024, 4), vec![0..1, 1..2]);
    assert_eq!(import_batches(&[512, 512], 1024, 4), vec![0..2]);
    assert_eq!(import_batches(&[512, 513], 1024, 4), vec![0..1, 1..2]);
    assert!(import_batches(&[], 1024, 2).is_empty());
    assert_eq!(import_batches(&[1], 1024, 2), vec![0..1]);
    assert_eq!(import_batches(&[1, 1], 1024, 0), vec![0..1, 1..2]);
}

#[test]
fn audit_formats_054_1_batch_budget_error_names_overflowing_file() {
    let directory = tempfile::tempdir().expect("tempdir");
    let good = directory.path().join("good.stl");
    let bad = directory.path().join("bad.ply");
    std::fs::write(&good, crate::read::tests::one_triangle_binary_stl()).expect("write STL");
    let bad_ply: &[u8] = b"ply\nformat ascii 1.0\nelement vertex 1000000000\n\
        property float x\nproperty float y\nproperty float z\n\
        element face 0\nproperty list uchar int vertex_indices\nend_header\n";
    std::fs::write(&bad, bad_ply).expect("write PLY");

    let Err((path, error)) = read_files_with_memory_budget(&[good, bad.clone()], 0) else {
        panic!("the PLY whose declared vertices exceed the budget must be refused");
    };

    assert!(
        matches!(error, FormatError::MemoryBudgetExceeded { .. }),
        "{error}"
    );
    assert_eq!(path, bad, "the budget error must name the overflowing PLY");
}
