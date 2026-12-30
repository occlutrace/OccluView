use occluview_core::Mesh;

use super::{import_batches, read_files_with_memory_budget};
use crate::error::FormatError;
use crate::support::memory::scene_import_memory_budget_bytes;

/// A binary STL of a flat grid of `side` by `side` squares, two triangles each.
fn grid_stl(side: u16) -> Vec<u8> {
    let mut triangles = Vec::new();
    for row in 0..side {
        for column in 0..side {
            let (x, y) = (f32::from(column), f32::from(row));
            let up = [0.0, 0.0, 1.0];
            for [a, b, c] in [
                [[x, y], [x + 1.0, y], [x + 1.0, y + 1.0]],
                [[x, y], [x + 1.0, y + 1.0], [x, y + 1.0]],
            ] {
                triangles.push([
                    up[0], up[1], up[2], a[0], a[1], 0.0, b[0], b[1], 0.0, c[0], c[1], 0.0,
                ]);
            }
        }
    }
    occluview_core::test_support::binary_stl(&triangles)
}

#[test]
fn files_too_large_to_read_together_are_read_one_by_one() {
    let directory = tempfile::tempdir().expect("tempdir");
    let small = directory.path().join("small.stl");
    let large = directory.path().join("large.stl");
    let small_bytes = grid_stl(32);
    let large_bytes = grid_stl(45);
    std::fs::write(&small, &small_bytes).expect("write STL");
    std::fs::write(&large, &large_bytes).expect("write STL");

    // Room for the small scan read as it is and the large one read welded after it.
    let (few, many) = (2 * 32 * 32, 2 * 45 * 45);
    let room = Mesh::estimated_scene_bytes_for(few, few * 3)
        + Mesh::estimated_scene_bytes_for(many, many / 20 * 11)
        + (64 << 10);
    assert!(
        room >= Mesh::estimated_scene_bytes_for(many, many * 3),
        "either scan alone must fit as it is, so the pair is not split up front"
    );
    let at_once: u64 = [&small_bytes, &large_bytes]
        .map(|bytes| crate::stl::estimate_peak_bytes(bytes).expect("estimate"))
        .into_iter()
        .sum();
    assert!(room < at_once, "the pair must not fit at once");

    let retained = scene_import_memory_budget_bytes() - room;
    let scene = read_files_with_memory_budget(&[small, large], retained)
        .unwrap_or_else(|(path, error)| panic!("{}: {error}", path.display()));

    let vertices: Vec<usize> = scene
        .meshes()
        .iter()
        .map(|entry| entry.mesh.vertices().len())
        .collect();
    assert_eq!(vertices, [few * 3, 46 * 46]);
}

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
fn batch_budget_error_names_overflowing_file() {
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
