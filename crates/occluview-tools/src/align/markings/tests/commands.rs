//! Marking commands: automatic masks, preservation and side swapping.

use super::*;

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
