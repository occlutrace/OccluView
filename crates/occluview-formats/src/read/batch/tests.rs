use super::import_batches;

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
