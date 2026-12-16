//! What a reading counts: contact clusters, area, and penetration depth.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::float_cmp,
    reason = "field statistics tests unwrap fixtures and compare exact values"
)]

mod support;

use occluview_contact::ContactSettings;
use support::{Mesh, bits, field, field_with, plate, quad, rotate_z_90};

#[test]
fn a_single_contact_reads_its_own_area_and_one_mark() {
    let subject = plate((5.0, 5.0, 10, 10, 0.0, false));
    let antagonist = plate((6.0, 6.0, 12, 12, -0.01, false));
    let measured = field(&subject, &antagonist);

    assert_eq!(measured.stats.contacts, 1, "one patch, one contact");
    assert!(
        (measured.stats.contact_area_mm2 - 100.0).abs() < 1.0,
        "a 10 by 10 mm plate reads {} mm² in contact",
        measured.stats.contact_area_mm2
    );
    let split = measured.stats.minus_x_area_mm2 + measured.stats.plus_x_area_mm2;
    assert!(
        (split - measured.stats.contact_area_mm2).abs() < 1e-6,
        "the left and right halves must add up to the whole"
    );
    assert_eq!(
        measured.stats.deepest_mm, 0.0,
        "a gap that never closes has no depth to report"
    );
}

#[test]
fn a_gap_above_the_touch_tolerance_contributes_no_area() {
    let subject = plate((5.0, 5.0, 10, 10, 0.0, false));
    let antagonist = plate((6.0, 6.0, 12, 12, -0.03, false));
    let measured = field(&subject, &antagonist);

    assert!(
        measured
            .subject_signed_mm
            .iter()
            .all(|value| (f64::from(*value) - 0.03).abs() < 1e-5),
        "every vertex reads the 0.03 mm gap"
    );
    assert_eq!(measured.stats.contact_area_mm2, 0.0);
    assert_eq!(measured.stats.contacts, 0);
    assert_eq!(measured.stats.deepest_mm, 0.0);
}

#[test]
fn two_contacts_four_millimetres_apart_stay_two() {
    // Half-millimeter cells spread cluster points a fraction of a cell past a contact edge.
    let subject = plate((5.0, 5.0, 20, 20, 0.0, false));
    let left = quad((-5.0, -2.0, -5.0, 5.0, -0.01, false));
    let right = quad((2.0, 5.0, -5.0, 5.0, -0.01, false));
    let two = field(&subject, &support::combine(&[left.clone(), right]));
    let one = field(&subject, &left);

    assert_eq!(two.stats.contacts, 2, "four millimetres is two marks");
    assert_eq!(one.stats.contacts, 1, "one plate is one mark");
    assert!(
        two.stats.minus_x_area_mm2 > 0.0 && two.stats.plus_x_area_mm2 > 0.0,
        "the marks sit on both sides of the surface's own centre"
    );
    assert!(
        (two.stats.minus_x_area_mm2 - two.stats.plus_x_area_mm2).abs() < 1e-6,
        "the two marks are the same size and the split is at the surface's centre"
    );
    // Whole-triangle counting credits half a cell along the open edge.
    assert!(
        (one.stats.contact_area_mm2 - 32.5).abs() < 0.5,
        "one 3 by 10 mm mark reads {} mm²",
        one.stats.contact_area_mm2
    );
    assert!(
        (two.stats.contact_area_mm2 - 65.0).abs() < 1.0,
        "two identical marks read {} mm²",
        two.stats.contact_area_mm2
    );
}

#[test]
fn nonfinite_vertex_positions_are_excluded_from_x_balance_center() {
    let subject = Mesh::new(
        &[
            [-2.0, -1.0, 0.0],
            [-1.0, -1.0, 0.0],
            [-2.0, 1.0, 0.0],
            [4.0, 0.0, 0.0],
            [f64::NAN, 0.0, 0.0],
            [-30.0, f64::NAN, 0.0],
        ],
        &[0, 1, 2],
    );
    let antagonist = quad((-3.0, -1.0, -2.0, 2.0, -0.01, false));
    let measured = field(&subject, &antagonist);

    assert!(measured.stats.contact_area_mm2 > 0.0);
    assert_eq!(
        measured.stats.minus_x_area_mm2,
        measured.stats.contact_area_mm2
    );
    assert_eq!(measured.stats.plus_x_area_mm2, 0.0);
}

#[test]
fn corner_area_and_x_split_follow_sampling_and_raw_orientation() {
    let coarse_subject = plate((5.0, 5.0, 1, 1, 0.0, false));
    let refined_subject = plate((5.0, 5.0, 10, 10, 0.0, false));
    let antagonist = quad((2.0, 4.0, 2.0, 4.0, -0.02, false));

    let coarse = field(&coarse_subject, &antagonist);
    let refined = field(&refined_subject, &antagonist);
    let center_vertex = (0..refined_subject.vertex_count())
        .find(|&vertex| {
            let point = refined_subject.vertex(vertex);
            point[0] == 3.0 && point[1] == 3.0
        })
        .expect("the refined grid samples the center of the opposing plate");
    assert!(
        (f64::from(refined.subject_signed_mm[center_vertex]) - 0.02).abs() < 1e-5,
        "the same physical gap is sampled at the refined center"
    );
    assert_eq!(coarse.stats.contact_area_mm2, 0.0);
    assert!(
        refined.stats.contact_area_mm2 > 4.0,
        "corner credit from triangles around the 4 mm² patch gives {}, not an exact clipped contour",
        refined.stats.contact_area_mm2
    );

    // Rotating both meshes keeps field and area but moves the patch to negative raw X.
    assert_eq!(refined.stats.minus_x_area_mm2, 0.0);
    assert!((refined.stats.plus_x_area_mm2 - refined.stats.contact_area_mm2).abs() < 1e-9);
    let rotated_subject = rotate_z_90(&refined_subject);
    let rotated_antagonist = rotate_z_90(&antagonist);
    let rotated = field(&rotated_subject, &rotated_antagonist);
    assert!((rotated.stats.contact_area_mm2 - refined.stats.contact_area_mm2).abs() < 1e-9);
    assert_eq!(rotated.stats.plus_x_area_mm2, 0.0);
    assert!((rotated.stats.minus_x_area_mm2 - rotated.stats.contact_area_mm2).abs() < 1e-9);
}

#[test]
fn flattening_collapses_a_patch_to_its_peak() {
    let subject = plate((1.0, 1.0, 4, 4, 0.0, false));
    let stepped = support::combine(&[
        quad((-1.0, 0.0, -1.0, 1.0, 0.05, false)),
        quad((0.0, 1.0, -1.0, 1.0, 0.10, false)),
    ]);

    let plain = field(&subject, &stepped);
    let depths = distinct(&plain.subject_signed_mm);
    assert_eq!(depths.len(), 2, "two depths before flattening: {depths:?}");
    assert!((depths[0] + 0.05).abs() < 1e-4 || (depths[0] + 0.1).abs() < 1e-4);
    assert!((depths[1] + 0.05).abs() < 1e-4 || (depths[1] + 0.1).abs() < 1e-4);

    let flattened = field_with(
        &subject,
        &stepped,
        ContactSettings {
            flatten_patches: true,
            ..ContactSettings::default()
        },
    );
    let peaks = distinct(&flattened.subject_signed_mm);
    assert_eq!(
        peaks.len(),
        1,
        "one patch must read one depth after flattening: {peaks:?}"
    );
    assert!(
        (peaks[0] + 0.1).abs() < 1e-4,
        "the patch collapsed to its deepest vertex, not to its shallowest: {}",
        peaks[0]
    );
    assert_eq!(
        plain.stats.deepest_mm, flattened.stats.deepest_mm,
        "the deepest penetration is the same number either way"
    );
}

#[test]
fn flattening_collapses_a_patch_on_the_antagonist_too() {
    let subject = plate((1.0, 1.0, 4, 4, 0.0, false));
    let stepped = Mesh::new(
        &[
            [-0.5, 0.0, -0.05],
            [-0.5, 1.0, -0.05],
            [0.0, 0.0, -0.10],
            [0.0, 1.0, -0.10],
            [0.5, 0.0, -0.05],
            [0.5, 1.0, -0.05],
        ],
        &[0, 1, 2, 1, 3, 2, 2, 3, 4, 3, 5, 4],
    );
    let plain = field(&subject, &stepped);
    assert_eq!(
        distinct(&plain.antagonist_signed_mm).len(),
        2,
        "two depths before flattening"
    );

    let flattened = field_with(
        &subject,
        &stepped,
        ContactSettings {
            flatten_patches: true,
            ..ContactSettings::default()
        },
    );
    let peaks = distinct(&flattened.antagonist_signed_mm);
    assert_eq!(
        peaks.len(),
        1,
        "one patch must read one depth on the antagonist: {peaks:?}"
    );
    assert!(
        (peaks[0] + 0.1).abs() < 1e-4,
        "the antagonist patch collapsed to its deepest vertex, not its shallowest: {}",
        peaks[0]
    );
}

#[test]
fn flattening_a_lone_vertex_changes_nothing() {
    let subject = Mesh::new(
        &[[-5.0, 0.0, 0.0], [0.0, 0.0, 0.0], [5.0, 0.0, 0.0]],
        &[0, 1, 2],
    );
    let spike = quad((-0.2, 0.2, -0.2, 0.2, 0.05, false));

    let plain = field(&subject, &spike);
    let flattened = field_with(
        &subject,
        &spike,
        ContactSettings {
            flatten_patches: true,
            ..ContactSettings::default()
        },
    );
    assert_eq!(
        bits(&plain.subject_signed_mm),
        bits(&flattened.subject_signed_mm)
    );
    let measured: Vec<f32> = plain
        .subject_signed_mm
        .iter()
        .copied()
        .filter(|value| value.is_finite())
        .collect();
    assert_eq!(measured.len(), 1, "one vertex was over the plate");
    assert!(
        (f64::from(measured[0]) + 0.05).abs() < 1e-4,
        "the lone penetrating vertex keeps its own depth"
    );
}

fn distinct(values: &[f32]) -> Vec<f64> {
    let mut seen: Vec<f64> = values
        .iter()
        .filter(|value| value.is_finite())
        .map(|value| f64::from(*value))
        .collect();
    seen.sort_by(|left, right| left.partial_cmp(right).unwrap());
    seen.dedup_by(|left, right| (*left - *right).abs() < 1e-6);
    seen
}
