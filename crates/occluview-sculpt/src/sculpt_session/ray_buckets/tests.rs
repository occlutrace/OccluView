use super::*;

fn broad_triangle() -> Vec<f32> {
    vec![0.0, 0.0, 0.0, 20_000.0, 0.0, 0.0, 0.0, 20_000.0, 0.0]
}

fn small_triangle() -> Vec<f32> {
    vec![0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 2.0, 0.0]
}

fn repeated_face_indices(count: usize) -> Vec<u32> {
    (0..count).flat_map(|_| [0, 1, 2]).collect()
}

#[test]
fn broad_finite_span_spills_without_enumerating_its_cells() {
    let verts = broad_triangle();
    let grid = TriBuckets::build(&verts, &[0, 1, 2], 2.0);

    assert_eq!(grid.triangle_cells, vec![None]);
    assert_eq!(grid.spilled_triangles, vec![0]);
    assert_eq!(grid.bucket_references, 0);
    assert!(grid.cell_triangles.is_empty());
    assert_eq!(grid.min_cell, (0, 0, 0));
    assert_eq!(grid.max_cell, (0, 0, 0));
}

#[test]
fn unrepresentable_cell_coordinates_and_count_overflow_spill() {
    let verts = vec![-f32::MAX, 0.0, 0.0, f32::MAX, 0.0, 0.0, 0.0, 1.0, 0.0];
    let grid = TriBuckets::build(&verts, &[0, 1, 2], 2.0);

    assert_eq!(grid.triangle_cells, vec![None]);
    assert_eq!(grid.spilled_triangles, vec![0]);
    assert!(grid.cell_triangles.is_empty());
    assert_eq!(
        span_cell_count((
            (i32::MIN, i32::MIN, i32::MIN),
            (i32::MAX, i32::MAX, i32::MAX)
        )),
        None
    );
}

#[test]
fn deformation_releases_and_reacquires_bucket_references() {
    let mut verts = broad_triangle();
    let tris = vec![0, 1, 2];
    let mut grid = TriBuckets::build(&verts, &tris, 2.0);
    assert_eq!(grid.spilled_triangles, vec![0]);

    verts[3] = 2.0;
    verts[7] = 2.0;
    grid.update_triangles(&verts, &tris, &[0]);
    assert_eq!(grid.triangle_cells.len(), 1);
    assert!(grid.triangle_cells[0].is_some());
    assert!(grid.spilled_triangles.is_empty());
    assert_eq!(grid.bucket_references, 4);
    assert_eq!(grid.cell_triangles.values().map(Vec::len).sum::<usize>(), 4);

    verts[3] = 20_000.0;
    verts[7] = 20_000.0;
    grid.update_triangles(&verts, &tris, &[0]);
    assert_eq!(grid.triangle_cells, vec![None]);
    assert_eq!(grid.spilled_triangles, vec![0]);
    assert_eq!(grid.bucket_references, 0);
    assert!(grid.cell_triangles.is_empty());
    assert_eq!(grid.min_cell, (0, 0, 0));
    assert_eq!(grid.max_cell, (0, 0, 0));
}

#[test]
fn overlapping_batch_updates_compact_each_affected_bucket_once() {
    let verts = small_triangle();
    let tris = repeated_face_indices(32);
    let mut grid = TriBuckets::build(&verts, &tris, 2.0);

    grid.update_triangles(&verts, &tris, &(0..32).collect::<Vec<_>>());

    assert_eq!(test_support::last_batch_cell_passes(), 4);
    assert_eq!(grid.bucket_references, 32 * 4);
    assert_eq!(grid.cell_triangles.len(), 4);
    assert!(grid.cell_triangles.values().all(|faces| faces.len() == 32));
}

#[test]
fn dropping_a_dense_tail_compacts_each_affected_bucket_once() {
    let verts = small_triangle();
    let tris = repeated_face_indices(32);
    let mut grid = TriBuckets::build(&verts, &tris, 2.0);

    grid.drop_triangles(16);

    assert_eq!(test_support::last_batch_cell_passes(), 4);
    assert_eq!(grid.triangle_cells.len(), 16);
    assert_eq!(grid.bucket_references, 16 * 4);
    assert_eq!(grid.cell_triangles.len(), 4);
    assert!(
        grid.cell_triangles
            .values()
            .all(|faces| faces == &(0..16).collect::<Vec<_>>())
    );
}

#[test]
fn reinserting_a_low_id_appends_after_untouched_bucket_members() {
    let mut verts = small_triangle();
    verts.extend_from_slice(&small_triangle());
    let tris = vec![0, 1, 2, 3, 4, 5];
    let mut grid = TriBuckets::build(&verts, &tris, 2.0);

    verts[3] = 1.5;
    verts[7] = 1.5;
    grid.update_triangles(&verts, &tris, &[0]);

    assert_eq!(grid.cell_triangles.get(&(0, 0, 0)), Some(&vec![1, 0]));
    assert_eq!(grid.triangle_cells[0], Some(((0, 0, 0), (0, 0, 0))));
    assert_eq!(grid.bucket_references, 5);
}

#[test]
fn appended_spills_are_removed_with_their_dense_tail() {
    let mut verts = small_triangle();
    verts.extend_from_slice(&[20_000.0, 0.0, 0.0, 0.0, 20_000.0, 0.0, 0.0, 0.0, 0.0]);
    let tris = vec![0, 1, 2, 3, 4, 5];
    let mut grid = TriBuckets::build(&verts, &tris[..3], 2.0);
    let base_references = grid.bucket_references;

    grid.insert_triangles(&verts, &tris, 1, 2);
    assert_eq!(
        grid.triangle_cells,
        vec![Some(((0, 0, 0), (1, 1, 0))), None]
    );
    assert_eq!(grid.spilled_triangles, vec![1]);
    assert_eq!(grid.bucket_references, base_references);

    grid.drop_triangles(1);
    assert_eq!(grid.triangle_cells.len(), 1);
    assert!(grid.spilled_triangles.is_empty());
    assert_eq!(grid.bucket_references, base_references);
    assert!(
        grid.cell_triangles
            .values()
            .all(|triangles| triangles == &[0])
    );
}

#[test]
fn history_reconcile_moves_live_slots_between_regular_and_spilled() {
    let mut verts = small_triangle();
    verts.extend_from_slice(&[20_000.0, 0.0, 0.0, 0.0, 20_000.0, 0.0, 0.0, 0.0, 0.0]);
    let tris = vec![0, 1, 2, 3, 4, 5];
    let mut grid = TriBuckets::build(&verts, &tris[..3], 2.0);

    grid.reconcile_history(&verts, &tris, 2, &[]);
    assert_eq!(grid.triangle_cells.len(), 2);
    assert_eq!(grid.spilled_triangles, vec![1]);

    verts[3] = 20_000.0;
    verts[7] = 20_000.0;
    grid.reconcile_history(&verts, &tris, 1, &[0, 1]);
    assert_eq!(grid.triangle_cells, vec![None]);
    assert_eq!(grid.spilled_triangles, vec![0]);
    assert_eq!(grid.bucket_references, 0);
    assert!(grid.cell_triangles.is_empty());

    verts[3] = 2.0;
    verts[7] = 2.0;
    grid.reconcile_history(&verts, &tris, 2, &[0]);
    assert_eq!(grid.triangle_cells.len(), 2);
    assert!(grid.triangle_cells[0].is_some());
    assert_eq!(grid.spilled_triangles, vec![1]);
    assert_eq!(grid.bucket_references, 4);
}

/// A large mesh must keep its faces in cells: a spilled face is tested by every ray cast.
#[test]
fn large_mesh_indexes_every_face_instead_of_spilling() {
    let verts = small_triangle();
    // Four cells per face: twice the floor budget in references.
    let count = MIN_BUCKET_REFERENCES / 2;
    let tris = repeated_face_indices(count);
    let grid = TriBuckets::build(&verts, &tris, 2.0);

    assert!(grid.spilled_triangles.is_empty());
    assert_eq!(grid.bucket_references, 4 * count);
}

#[test]
fn growth_past_the_built_size_raises_the_budget() {
    let verts = small_triangle();
    let count = MIN_BUCKET_REFERENCES / 2;
    let tris = repeated_face_indices(count);
    let mut grid = TriBuckets::build(&verts, &tris[..3], 2.0);

    grid.insert_triangles(&verts, &tris, 1, count as u32);

    assert!(grid.spilled_triangles.is_empty());
    assert_eq!(grid.bucket_references, 4 * count);
}
