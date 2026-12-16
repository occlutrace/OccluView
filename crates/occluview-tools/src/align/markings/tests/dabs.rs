//! Dab, revision, stroke and geometry tests for markings.

use super::*;

#[test]
fn both_scans_can_be_marked_and_neither_has_to_be_chosen_first() {
    let positions = grid(16);
    let mut markings = Markings::default();

    let on_moving = markings.dab(
        AlignSide::Moving,
        &mesh(&positions),
        &dab_at(DVec3::ZERO, 2.0, false),
    );
    let on_fixed = markings.dab(
        AlignSide::Fixed,
        &mesh(&positions),
        &dab_at(DVec3::ZERO, 2.0, false),
    );

    assert!(on_moving > 0, "the dab on the moving scan marked nothing");
    assert!(on_fixed > 0, "the dab on the fixed scan marked nothing");
    assert!(marked(&markings, AlignSide::Moving, 16 * 16, 8 * 16 + 8));
    assert!(marked(&markings, AlignSide::Fixed, 16 * 16, 8 * 16 + 8));
}

#[test]
fn marking_one_scan_leaves_the_other_untouched() {
    let positions = grid(16);
    let mut markings = Markings::default();
    markings.dab(
        AlignSide::Moving,
        &mesh(&positions),
        &dab_at(DVec3::ZERO, 2.0, false),
    );
    assert!(markings.mask_for(AlignSide::Moving, on(16 * 16)).is_some());
    assert!(
        markings.mask_for(AlignSide::Fixed, on(16 * 16)).is_none(),
        "a dab on one scan invented a mask on the other"
    );
}

#[test]
fn a_dab_that_changes_nothing_does_not_bump_the_revision() {
    let positions = grid(8);
    let handle = mesh(&positions);
    let mut markings = Markings::default();

    markings.dab(AlignSide::Moving, &handle, &dab_at(DVec3::ZERO, 2.0, false));
    let after_real_dab = markings.revision();

    let changed = markings.dab(
        AlignSide::Moving,
        &handle,
        &dab_at(DVec3::new(500.0, 500.0, 500.0), 1.0, false),
    );

    assert_eq!(changed, 0, "a dab far off the mesh marked something");
    assert_eq!(
        markings.revision(),
        after_real_dab,
        "a dab that changed nothing still invalidated every cache"
    );
}

#[test]
fn a_dab_that_changes_nothing_opens_no_stroke() {
    let positions = grid(8);
    let handle = mesh(&positions);
    let mut markings = Markings::default();

    let changed = markings.dab(
        AlignSide::Moving,
        &handle,
        &dab_at(DVec3::new(500.0, 500.0, 500.0), 1.0, false),
    );

    assert_eq!(changed, 0);
    assert!(
        !markings.close_stroke(),
        "a dab that changed nothing opened a stroke"
    );
}

#[test]
fn every_change_that_does_something_moves_the_revision() {
    let positions = grid(8);
    let handle = mesh(&positions);
    let mut markings = Markings::default();
    let mut seen = vec![markings.revision()];

    markings.dab(AlignSide::Moving, &handle, &dab_at(DVec3::ZERO, 2.0, false));
    seen.push(markings.revision());
    let _ = markings.apply_command(
        AlignSide::Fixed,
        MaskCommand::FitNowhere,
        &handle,
        &AutomaticKeep {
            centres: &[],
            radius_mm: 0.0,
        },
    );
    seen.push(markings.revision());
    markings.clear();
    seen.push(markings.revision());

    let mut unique = seen.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(
        unique.len(),
        seen.len(),
        "two different marking states shared one revision: {seen:?}"
    );
}

#[test]
fn clearing_an_unmarked_pair_costs_no_re_measure() {
    let mut markings = Markings::default();
    let before = markings.revision();
    assert!(!markings.clear(), "clear reported work it did not do");
    assert_eq!(markings.revision(), before);
}

#[test]
fn a_mask_taken_on_other_geometry_is_not_a_reading_about_this_mesh() {
    let positions = grid(8);
    let handle = mesh(&positions);
    let mut markings = Markings::default();
    markings.dab(AlignSide::Moving, &handle, &dab_at(DVec3::ZERO, 3.0, false));

    assert!(
        markings
            .mask_for(AlignSide::Moving, handle.identity())
            .is_some()
    );
    assert!(
        markings.mask_for(AlignSide::Moving, on(999)).is_none(),
        "a mask from a mesh of another size was handed out for this one"
    );

    let same_size_other_mesh = MaskIdentity {
        geometry: SUBJECT + 1,
        vertex_count: handle.vertex_count,
    };
    assert!(
        markings
            .mask_for(AlignSide::Moving, same_size_other_mesh)
            .is_none(),
        "identical vertex counts are not identical meshes"
    );
    assert!(
        markings.stale_for(AlignSide::Moving, same_size_other_mesh),
        "the operator has to be told their markings do not apply to this mesh"
    );
    assert!(
        !markings.stale_for(AlignSide::Moving, handle.identity()),
        "marks that still fit their own mesh are not stale"
    );
    assert!(
        !markings.stale_for(AlignSide::Fixed, same_size_other_mesh),
        "a side that was never marked has nothing to go stale"
    );
}

#[test]
fn a_stroke_closes_exactly_once() {
    let positions = grid(8);
    let handle = mesh(&positions);
    let mut markings = Markings::default();

    assert!(
        !markings.close_stroke(),
        "a stroke was open before anything was painted"
    );
    markings.dab(AlignSide::Moving, &handle, &dab_at(DVec3::ZERO, 2.0, false));
    assert!(
        markings.close_stroke(),
        "a dab did not open a stroke, so the release would never re-measure"
    );
    assert!(
        !markings.close_stroke(),
        "the stroke closed twice from one press"
    );
}

#[test]
fn an_erase_reports_the_vertices_it_cleared() {
    let positions = grid(16);
    let handle = mesh(&positions);
    let mut markings = Markings::default();
    markings.dab(AlignSide::Moving, &handle, &dab_at(DVec3::ZERO, 4.0, false));

    let cleared = markings.dab(AlignSide::Moving, &handle, &dab_at(DVec3::ZERO, 2.0, true));

    assert!(cleared > 0, "the erase cleared nothing");
    assert_eq!(
        markings.touched(AlignSide::Moving).len(),
        cleared,
        "the touched list disagrees with the reported count"
    );
    assert!(
        !marked(&markings, AlignSide::Moving, 16 * 16, 8 * 16 + 8),
        "the vertex under the eraser is still marked"
    );
}

#[test]
fn each_side_keeps_its_own_touched_list() {
    let positions = grid(16);
    let handle = mesh(&positions);
    let mut markings = Markings::default();

    markings.dab(
        AlignSide::Moving,
        &handle,
        &dab_at(DVec3::new(-3.0, 0.0, 0.0), 2.0, false),
    );
    let moving_touched = markings.touched(AlignSide::Moving).to_vec();

    markings.dab(
        AlignSide::Fixed,
        &handle,
        &dab_at(DVec3::new(3.0, 0.0, 0.0), 2.0, false),
    );

    assert!(
        !moving_touched.is_empty(),
        "the first dab must report the vertices it changed"
    );
    assert_eq!(
        markings.touched(AlignSide::Moving),
        moving_touched.as_slice(),
        "a dab on the other scan overwrote this side's touched list"
    );
    assert!(
        !markings.touched(AlignSide::Fixed).is_empty()
            && markings.touched(AlignSide::Fixed) != moving_touched.as_slice(),
        "each side must report the vertices its own dab changed"
    );
}

#[test]
fn a_missed_dab_on_a_clean_side_leaves_no_mask() {
    let positions = grid(8);
    let handle = mesh(&positions);
    let mut markings = Markings::default();
    let before = markings.revision();
    let changed = markings.dab(
        AlignSide::Moving,
        &handle,
        &dab_at(DVec3::new(500.0, 500.0, 500.0), 1.0, false),
    );
    assert_eq!(changed, 0);
    assert!(
        markings
            .mask_for(AlignSide::Moving, handle.identity())
            .is_none(),
        "a dab that touched no vertex installed a mask"
    );
    assert!(!markings.has_any_mask());
    assert!(!markings.clear(), "clear reported work after a missed dab");
    assert_eq!(markings.revision(), before);
}

#[test]
fn a_dab_on_a_new_geometry_starts_from_a_clean_mask() {
    let positions = grid(16);
    let old_geometry = mesh(&positions);
    let mut markings = Markings::default();
    let first = markings.dab(
        AlignSide::Moving,
        &old_geometry,
        &dab_at(DVec3::ZERO, 4.0, false),
    );
    assert!(first > 0, "the first dab must mark something");

    let new_geometry = MarkedMesh {
        positions: &positions,
        pose: Rigid::IDENTITY,
        vertex_count: positions.len() / 3,
        geometry: SUBJECT + 1,
    };
    let second = markings.dab(
        AlignSide::Moving,
        &new_geometry,
        &dab_at(DVec3::new(-3.0, 0.0, 0.0), 1.0, false),
    );

    assert!(second > 0, "the second dab must mark something");
    let mask = markings
        .mask_for(AlignSide::Moving, new_geometry.identity())
        .expect("the new geometry keeps a mask");
    assert_eq!(
        excluded_count(mask.as_slice()),
        second,
        "the new geometry inherited marks from the previous geometry's mask"
    );
    assert!(markings.has_marks(AlignSide::Moving, new_geometry.identity()));
}

#[test]
fn a_dab_reuses_the_mask_allocation_when_no_reader_holds_it() {
    let positions = grid(16);
    let handle = mesh(&positions);
    let mut markings = Markings::default();
    markings.dab(
        AlignSide::Moving,
        &handle,
        &dab_at(DVec3::new(-2.0, 0.0, 0.0), 1.5, false),
    );
    let before = markings
        .mask_for(AlignSide::Moving, handle.identity())
        .expect("the first dab installs a mask");
    let allocation = std::sync::Arc::as_ptr(&before);
    drop(before);

    let changed = markings.dab(
        AlignSide::Moving,
        &handle,
        &dab_at(DVec3::new(2.0, 0.0, 0.0), 1.5, false),
    );

    assert!(changed > 0, "the second dab must mark new vertices");
    let after = markings
        .mask_for(AlignSide::Moving, handle.identity())
        .expect("the updated mask stays installed");
    assert_eq!(
        std::sync::Arc::as_ptr(&after),
        allocation,
        "a dab copied the resident mask although no other reader held it"
    );
}
