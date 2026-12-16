//! Behaviour tests for markings on both scans.

#![allow(clippy::expect_used)]

use glam::DVec3;

use occluview_align::{EXCLUDED, INCLUDED, MaskEdit, Rigid};

use super::{AlignSide, AutomaticKeep, MarkedMesh, Markings, MaskCommand, MaskIdentity};

const SUBJECT: u64 = 7;

fn excluded_count(mask: &[u8]) -> usize {
    mask.iter()
        .fold(0, |count, &slot| count + usize::from(slot == EXCLUDED))
}

fn on(vertex_count: usize) -> MaskIdentity {
    MaskIdentity {
        geometry: SUBJECT,
        vertex_count,
    }
}

fn marked(markings: &Markings, side: AlignSide, vertices: usize, vertex: usize) -> bool {
    markings
        .mask_for(side, on(vertices))
        .and_then(|mask| mask.get(vertex).copied())
        .is_some_and(|slot| slot == EXCLUDED)
}

/// A flat grid of vertices 1 mm apart, centered on the origin.
fn grid(side_vertices: usize) -> Vec<f32> {
    let mut positions = Vec::with_capacity(side_vertices * side_vertices * 3);
    #[allow(
        clippy::cast_precision_loss,
        reason = "Grid coordinates are small test integers converted to f32."
    )]
    for row in 0..side_vertices {
        for column in 0..side_vertices {
            positions.push(column as f32 - side_vertices as f32 / 2.0);
            positions.push(row as f32 - side_vertices as f32 / 2.0);
            positions.push(0.0);
        }
    }
    positions
}

fn mesh(positions: &[f32]) -> MarkedMesh<'_> {
    MarkedMesh {
        positions,
        pose: Rigid::IDENTITY,
        vertex_count: positions.len() / 3,
        geometry: SUBJECT,
    }
}

fn dab_at(center: DVec3, radius_mm: f64, erase: bool) -> MaskEdit {
    MaskEdit {
        center,
        radius_mm,
        erase,
    }
}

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
fn fit_everywhere_leaves_nothing_marked_and_fit_nowhere_leaves_everything() {
    let positions = grid(12);
    let handle = mesh(&positions);
    let mut markings = Markings::default();

    let nowhere = markings
        .apply_command(
            AlignSide::Moving,
            MaskCommand::FitNowhere,
            &handle,
            &AutomaticKeep {
                centres: &[],
                radius_mm: 0.0,
            },
        )
        .expect("fit nowhere returns an outcome");
    let all = markings
        .mask_for(AlignSide::Moving, handle.identity())
        .expect("fit nowhere makes a mask");
    assert!(all.iter().all(|slot| *slot == EXCLUDED));

    let everywhere = markings
        .apply_command(
            AlignSide::Moving,
            MaskCommand::FitEverywhere,
            &handle,
            &AutomaticKeep {
                centres: &[],
                radius_mm: 0.0,
            },
        )
        .expect("fit everywhere returns an outcome");
    let none = markings
        .mask_for(AlignSide::Moving, handle.identity())
        .expect("fit everywhere keeps the mask, emptied");
    assert!(none.iter().all(|slot| *slot == INCLUDED));
    assert_eq!(nowhere.vertex_count, 144);
    assert_eq!(nowhere.marked, 144);
    assert_eq!(everywhere.vertex_count, 144);
    assert_eq!(everywhere.marked, 0);
}

#[test]
fn mark_automatic_refuses_without_a_single_arrow() {
    let positions = grid(8);
    let handle = mesh(&positions);
    let mut markings = Markings::default();

    let reached = markings.apply_command(
        AlignSide::Moving,
        MaskCommand::MarkAutomatic,
        &handle,
        &AutomaticKeep {
            centres: &[],
            radius_mm: 3.0,
        },
    );

    assert!(
        reached.is_none(),
        "mark automatic ran with no arrows to keep"
    );
    assert!(
        markings
            .mask_for(AlignSide::Moving, handle.identity())
            .is_none()
    );
}

#[test]
fn mark_automatic_keeps_the_discs_and_marks_out_the_rest() {
    let positions = grid(24);
    let handle = mesh(&positions);
    let mut markings = Markings::default();

    let outcome = markings
        .apply_command(
            AlignSide::Moving,
            MaskCommand::MarkAutomatic,
            &handle,
            &AutomaticKeep {
                centres: &[DVec3::ZERO],
                radius_mm: 3.0,
            },
        )
        .expect("mark automatic returns an outcome");

    assert!(
        !marked(&markings, AlignSide::Moving, 24 * 24, 12 * 24 + 12),
        "the vertex under the arrow was marked out of the match"
    );
    assert!(
        marked(&markings, AlignSide::Moving, 24 * 24, 0),
        "the far corner was left in the match"
    );
    let mask = markings
        .mask_for(AlignSide::Moving, handle.identity())
        .expect("mark automatic leaves a mask");
    assert_eq!(outcome.vertex_count, 24 * 24);
    assert_eq!(
        outcome.marked,
        excluded_count(mask.as_slice()),
        "the reported marked count disagrees with the mask"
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
fn a_whole_mesh_command_forgets_the_last_dab() {
    let positions = grid(16);
    let handle = mesh(&positions);
    let mut markings = Markings::default();

    markings.dab(AlignSide::Moving, &handle, &dab_at(DVec3::ZERO, 2.0, false));
    assert!(
        !markings.touched(AlignSide::Moving).is_empty(),
        "the dab touched no vertices"
    );

    let _ = markings.apply_command(
        AlignSide::Moving,
        MaskCommand::FitNowhere,
        &handle,
        &AutomaticKeep {
            centres: &[],
            radius_mm: 0.0,
        },
    );

    assert!(
        markings.touched(AlignSide::Moving).is_empty(),
        "a whole-mesh command left the previous dab's vertices for a sparse patch to repaint"
    );
}

#[test]
fn clearing_drops_the_markings_on_both_scans_together() {
    let positions = grid(8);
    let handle = mesh(&positions);
    let mut markings = Markings::default();
    markings.dab(AlignSide::Moving, &handle, &dab_at(DVec3::ZERO, 2.0, false));
    markings.dab(AlignSide::Fixed, &handle, &dab_at(DVec3::ZERO, 2.0, false));

    assert!(markings.clear());

    assert!(
        markings
            .mask_for(AlignSide::Moving, handle.identity())
            .is_none()
    );
    assert!(
        markings
            .mask_for(AlignSide::Fixed, handle.identity())
            .is_none()
    );
    assert!(!markings.has_any_mask());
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
fn a_mask_stops_counting_as_marks_once_the_last_one_is_erased() {
    let positions = grid(16);
    let handle = mesh(&positions);
    let on = handle.identity();
    let mut markings = Markings::default();
    assert!(
        !markings.has_marks(AlignSide::Moving, on),
        "nothing is marked before the first dab"
    );

    markings.dab(AlignSide::Moving, &handle, &dab_at(DVec3::ZERO, 3.0, false));
    assert!(
        markings.has_marks(AlignSide::Moving, on),
        "a dabbed scan must count as marked"
    );

    markings.dab(AlignSide::Moving, &handle, &dab_at(DVec3::ZERO, 20.0, true));
    assert!(
        markings.mask_for(AlignSide::Moving, on).is_some(),
        "the mask itself survives the erase; only the preview is dropped"
    );
    assert!(
        !markings.has_marks(AlignSide::Moving, on),
        "a mask that marks nothing must not keep the overlay up"
    );
}

#[test]
fn swapping_the_roles_takes_the_marking_and_its_touched_list_with_it() {
    let positions = grid(16);
    let handle = mesh(&positions);
    let on = handle.identity();
    let mut markings = Markings::default();
    markings.dab(AlignSide::Moving, &handle, &dab_at(DVec3::ZERO, 3.0, false));
    let painted = markings.touched(AlignSide::Moving).to_vec();
    assert!(!painted.is_empty(), "the dab must have marked something");

    assert!(markings.swap_sides(), "a marked pair has sides to swap");

    assert!(
        markings.mask_for(AlignSide::Fixed, on).is_some(),
        "the mask follows the surface it was painted on"
    );
    assert!(
        markings.mask_for(AlignSide::Moving, on).is_none(),
        "the other side must not inherit the region"
    );
    assert_eq!(
        markings.touched(AlignSide::Fixed),
        painted.as_slice(),
        "the touched list belongs to the same surface as the mask"
    );
}

#[test]
fn every_command_can_report_one_named_scan() {
    for command in MaskCommand::ALL {
        assert!(!command.report_side_key().as_str().is_empty());
        assert_ne!(command.report_side_key(), command.report_key());
    }
}

#[test]
fn inverting_the_mask_clears_marks_and_marks_the_rest() {
    let positions = grid(8);
    let handle = mesh(&positions);
    let mut markings = Markings::default();
    markings.dab(AlignSide::Moving, &handle, &dab_at(DVec3::ZERO, 2.0, false));
    let before = markings
        .mask_for(AlignSide::Moving, handle.identity())
        .expect("the dab leaves a mask");
    let marked_before = excluded_count(&before);
    assert!(marked_before > 0, "the fixture needs marked vertices");

    let outcome = markings
        .apply_command(
            AlignSide::Moving,
            MaskCommand::InvertMarkings,
            &handle,
            &AutomaticKeep {
                centres: &[],
                radius_mm: 0.0,
            },
        )
        .expect("inversion returns an outcome");

    assert_eq!(outcome.vertex_count, 64);
    assert_eq!(outcome.marked, 64 - marked_before);
    let after = markings
        .mask_for(AlignSide::Moving, handle.identity())
        .expect("the inverted mask stays resident");
    assert_eq!(excluded_count(&after), outcome.marked);
    for (old, new) in before.iter().zip(after.iter()) {
        assert_ne!(*old, *new, "a vertex kept its mask byte across inversion");
    }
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
fn a_whole_mesh_command_on_an_empty_mesh_is_refused() {
    let handle = mesh(&[]);
    let mut markings = Markings::default();
    let before = markings.revision();

    let outcome = markings.apply_command(
        AlignSide::Moving,
        MaskCommand::FitNowhere,
        &handle,
        &AutomaticKeep {
            centres: &[],
            radius_mm: 0.0,
        },
    );

    assert!(
        outcome.is_none(),
        "a whole-mesh command on a mesh with no vertices returned an outcome"
    );
    assert!(
        markings
            .mask_for(AlignSide::Moving, handle.identity())
            .is_none()
    );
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
