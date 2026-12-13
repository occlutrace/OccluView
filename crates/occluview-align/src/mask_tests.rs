use crate::Rigid;
use glam::{DQuat, DVec3};

use super::{apply_brush, invert, set_all, MaskEdit, VERTICES_PER_CHUNK, EXCLUDED, INCLUDED};

/// A dab that discards its touched indices when only the mask matters.
fn dab_into(mask: &mut [u8], positions: &[f32], pose: Rigid, edit: &MaskEdit) -> usize {
    apply_brush(mask, positions, pose, edit, &mut Vec::new())
}

/// Ten vertices spaced one millimetre apart along x.
fn line(count: usize) -> Vec<f32> {
    (0..count)
        .flat_map(|index| {
            #[allow(clippy::cast_precision_loss)]
            let x = index as f32;
            [x, 0.0, 0.0]
        })
        .collect()
}

fn dab(center: f64, radius_mm: f64, erase: bool) -> MaskEdit {
    MaskEdit {
        center: DVec3::new(center, 0.0, 0.0),
        radius_mm,
        erase,
    }
}

#[test]
fn the_brush_marks_only_vertices_inside_its_radius() {
    let positions = line(10);
    let mut mask = vec![INCLUDED; 10];
    let changed = dab_into(
        &mut mask,
        &positions,
        Rigid::IDENTITY,
        &dab(2.0, 1.5, false),
    );
    assert_eq!(changed, 3);
    assert_eq!(&mask[..5], &[0, 1, 1, 1, 0]);
}

#[test]
fn a_second_identical_dab_changes_nothing() {
    let positions = line(10);
    let mut mask = vec![INCLUDED; 10];
    dab_into(
        &mut mask,
        &positions,
        Rigid::IDENTITY,
        &dab(5.0, 2.0, false),
    );
    let again = dab_into(
        &mut mask,
        &positions,
        Rigid::IDENTITY,
        &dab(5.0, 2.0, false),
    );
    assert_eq!(again, 0, "an unchanged dab must not report work");
}

#[test]
fn erasing_undoes_painting() {
    let positions = line(10);
    let mut mask = vec![INCLUDED; 10];
    dab_into(
        &mut mask,
        &positions,
        Rigid::IDENTITY,
        &dab(5.0, 2.0, false),
    );
    dab_into(&mut mask, &positions, Rigid::IDENTITY, &dab(5.0, 2.0, true));
    assert!(mask.iter().all(|slot| *slot == INCLUDED));
}

#[test]
fn the_brush_works_in_the_posed_frame() {
    let positions = line(10);
    let mut mask = vec![INCLUDED; 10];
    let pose = Rigid::new(DQuat::IDENTITY, DVec3::new(100.0, 0.0, 0.0));
    dab_into(&mut mask, &positions, pose, &dab(102.0, 1.5, false));
    assert_eq!(
        &mask[..5],
        &[0, 1, 1, 1, 0],
        "the brush must follow the scan that was moved"
    );
}

#[test]
fn set_all_and_invert_are_exact_opposites() {
    let mut mask = vec![INCLUDED; 6];
    set_all(&mut mask, true);
    assert!(mask.iter().all(|slot| *slot == EXCLUDED));
    invert(&mut mask);
    assert!(mask.iter().all(|slot| *slot == INCLUDED));
}

#[test]
fn a_short_mask_leaves_the_rest_of_the_mesh_alone() {
    let positions = line(10);
    let mut mask = vec![INCLUDED; 3];
    let changed = dab_into(
        &mut mask,
        &positions,
        Rigid::IDENTITY,
        &dab(8.0, 2.0, false),
    );
    assert_eq!(changed, 0, "a stale mask must not paint the wrong vertices");
}

#[test]
fn a_non_finite_or_empty_brush_is_ignored() {
    let positions = line(10);
    let mut mask = vec![INCLUDED; 10];
    let nan = MaskEdit {
        center: DVec3::new(f64::NAN, 0.0, 0.0),
        radius_mm: 2.0,
        erase: false,
    };
    assert_eq!(dab_into(&mut mask, &positions, Rigid::IDENTITY, &nan), 0);
    assert_eq!(
        dab_into(
            &mut mask,
            &positions,
            Rigid::IDENTITY,
            &dab(5.0, 0.0, false)
        ),
        0
    );
    assert!(mask.iter().all(|slot| *slot == INCLUDED));
}

#[test]
fn a_large_finite_brush_does_not_paint_vertices_outside_its_radius() {
    let mut mask = [INCLUDED];
    let mut touched = Vec::new();
    let changed = apply_brush(
        &mut mask,
        &[0.0, 0.0, 0.0],
        Rigid::IDENTITY,
        &dab(1e300, 1e200, false),
        &mut touched,
    );
    assert_eq!(changed, 0);
    assert_eq!(mask, [INCLUDED]);
    assert!(touched.is_empty());
}
/// A dab reports every vertex it changed and nothing else, because the
/// caller uploads exactly what the dab reports.
#[test]
fn a_dab_reports_exactly_the_vertices_it_changed() {
    let positions = line(10);
    let mut mask = vec![INCLUDED; 10];
    let mut touched = Vec::new();
    let changed = apply_brush(
        &mut mask,
        &positions,
        Rigid::IDENTITY,
        &dab(4.0, 1.5, false),
        &mut touched,
    );
    assert_eq!(changed, touched.len());
    assert_eq!(touched, vec![3, 4, 5]);
    for (vertex, slot) in mask.iter().enumerate() {
        let reported = u32::try_from(vertex).is_ok_and(|index| touched.contains(&index));
        assert_eq!(
            *slot == EXCLUDED,
            reported,
            "vertex {vertex} disagrees with what the dab reported"
        );
    }

    // A second dab over the same place changes nothing and reports nothing,
    // which is what lets the caller skip the upload entirely.
    touched.clear();
    let again = apply_brush(
        &mut mask,
        &positions,
        Rigid::IDENTITY,
        &dab(4.0, 1.5, false),
        &mut touched,
    );
    assert_eq!(again, 0);
    assert!(touched.is_empty());
}

/// Parallel, so the order has to be pinned: a caller uploading in the order
/// it was handed must get the same bytes on every machine.
#[test]
fn the_reported_indices_come_out_in_vertex_order() {
    let positions = line(20_000);
    let mut mask = vec![INCLUDED; 20_000];
    let mut touched = Vec::new();
    apply_brush(
        &mut mask,
        &positions,
        Rigid::IDENTITY,
        &dab(10_000.0, 9_000.0, false),
        &mut touched,
    );
    assert!(touched.len() > VERTICES_PER_CHUNK, "the dab must span several chunks");
    assert!(
        touched.windows(2).all(|pair| pair[0] < pair[1]),
        "the indices came back out of order"
    );
}
