//! Exclusion-mask tests: brush coverage, the posed frame, reported order, and rejected dabs.

use glam::{DQuat, DVec3};

use super::{EXCLUDED, INCLUDED, MaskEdit, VERTICES_PER_CHUNK, apply_brush, invert, set_all};
use crate::Rigid;

/// A dab that discards its touched indices when only the mask matters.
fn dab_into(mask: &mut [u8], positions: &[f32], pose: Rigid, edit: &MaskEdit) -> usize {
    apply_brush(mask, positions, pose, edit, &mut Vec::new())
}

/// Vertices one millimeter apart along x.
fn line(count: usize) -> Vec<f32> {
    (0..count)
        .flat_map(|index| {
            #[expect(
                clippy::cast_precision_loss,
                reason = "test line index is a small integer"
            )]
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
fn painting_an_already_excluded_nonzero_vertex_reports_no_change() {
    let positions = line(3);
    let mut mask = vec![2, INCLUDED, INCLUDED];
    let mut touched = Vec::new();
    let changed = apply_brush(
        &mut mask,
        &positions,
        Rigid::IDENTITY,
        &dab(0.0, 0.5, false),
        &mut touched,
    );
    assert_eq!(changed, 0, "a nonzero byte already excludes the vertex");
    assert!(touched.is_empty());
    assert_eq!(mask, vec![2, INCLUDED, INCLUDED]);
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
fn set_all_false_includes_every_vertex() {
    let mut mask = vec![EXCLUDED; 4];
    set_all(&mut mask, false);
    assert_eq!(mask, vec![INCLUDED; 4]);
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
fn vertices_without_a_position_are_skipped() {
    let positions = line(3);
    let mut mask = vec![INCLUDED; 10];
    let mut touched = Vec::new();
    let changed = apply_brush(
        &mut mask,
        &positions,
        Rigid::IDENTITY,
        &dab(0.0, 100.0, false),
        &mut touched,
    );
    assert_eq!(changed, 3);
    assert_eq!(touched, vec![0, 1, 2]);
    assert!(mask[3..].iter().all(|slot| *slot == INCLUDED));
}

#[test]
fn a_non_finite_position_is_skipped() {
    let positions = [0.0, 0.0, 0.0, f32::NAN, 0.0, 0.0, 2.0, 0.0, 0.0];
    let mut mask = vec![INCLUDED; 3];
    let mut touched = Vec::new();
    let changed = apply_brush(
        &mut mask,
        &positions,
        Rigid::IDENTITY,
        &dab(0.0, 10.0, false),
        &mut touched,
    );
    assert_eq!(changed, 2);
    assert_eq!(touched, vec![0, 2]);
    assert_eq!(mask, vec![EXCLUDED, INCLUDED, EXCLUDED]);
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
fn a_non_finite_or_negative_radius_is_ignored() {
    let positions = line(10);
    let mut mask = vec![INCLUDED; 10];
    for radius in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN, -1.0] {
        assert_eq!(
            dab_into(
                &mut mask,
                &positions,
                Rigid::IDENTITY,
                &dab(5.0, radius, false)
            ),
            0,
            "radius {radius} must be refused"
        );
    }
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

/// Parallel chunks must not disturb ascending vertex order.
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
    assert!(
        touched.len() > VERTICES_PER_CHUNK,
        "the dab must span several chunks"
    );
    assert!(
        touched.windows(2).all(|pair| pair[0] < pair[1]),
        "the indices came back out of order"
    );
}

#[test]
fn vertices_exactly_at_the_brush_radius_are_included() {
    let positions = line(10);
    let mut mask = vec![INCLUDED; 10];
    let changed = dab_into(
        &mut mask,
        &positions,
        Rigid::IDENTITY,
        &dab(5.0, 2.0, false),
    );
    assert_eq!(changed, 5);
    assert_eq!(mask[2], INCLUDED);
    assert_eq!(mask[3], EXCLUDED);
    assert_eq!(mask[7], EXCLUDED);
    assert_eq!(mask[8], INCLUDED);
}

#[test]
fn a_dab_appends_to_touched_without_clearing_it() {
    let positions = line(10);
    let mut mask = vec![INCLUDED; 10];
    let mut touched = vec![7];
    let changed = apply_brush(
        &mut mask,
        &positions,
        Rigid::IDENTITY,
        &dab(4.0, 1.5, false),
        &mut touched,
    );
    assert_eq!(changed, 3);
    assert_eq!(touched, vec![7, 3, 4, 5]);
}

#[test]
fn inverting_a_mixed_mask_swaps_both_states() {
    let mut mask = [INCLUDED, EXCLUDED, INCLUDED, EXCLUDED];
    invert(&mut mask);
    assert_eq!(mask, [EXCLUDED, INCLUDED, EXCLUDED, INCLUDED]);
    invert(&mut mask);
    assert_eq!(mask, [INCLUDED, EXCLUDED, INCLUDED, EXCLUDED]);
}

#[test]
fn inverting_treats_every_nonzero_byte_as_excluded() {
    let mut mask = [2_u8, INCLUDED, 255, EXCLUDED];
    invert(&mut mask);
    assert_eq!(mask, [INCLUDED, EXCLUDED, INCLUDED, INCLUDED]);
}

#[test]
fn audit_align_002_1_vertex_exactly_on_the_brush_radius_is_included() {
    // 3^2 + 4^2 + 12^2 = 169 = 13^2: this vertex sits exactly on the 13 mm sphere.
    let positions = [3.0_f32, 4.0, 12.0];
    let mut mask = [INCLUDED];
    let mut touched = Vec::new();
    let changed = apply_brush(
        &mut mask,
        &positions,
        Rigid::IDENTITY,
        &MaskEdit {
            center: DVec3::ZERO,
            radius_mm: 13.0,
            erase: false,
        },
        &mut touched,
    );
    assert_eq!(
        changed, 1,
        "a vertex at exactly the brush radius must be included"
    );
    assert_eq!(mask, [EXCLUDED]);
    assert_eq!(touched, vec![0]);
}
