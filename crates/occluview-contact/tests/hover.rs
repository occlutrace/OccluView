//! Reading a value off the surface: its side of touch, magnitude, and corner blend.

#![allow(
    clippy::expect_used,
    clippy::float_cmp,
    reason = "hover tests expect finite readings and compare exact values"
)]

use occluview_contact::{
    ContactReading, ContactReadingKind, FIELD_FAR_SENTINEL_MM, NO_CONTACT_MM,
    interpolate_field_at_triangle, is_no_contact,
};

#[test]
fn penetration_starts_only_deeper_than_the_epsilon() {
    let at_epsilon = ContactReading::from_signed_mm(-0.001).expect("a finite reading");
    assert_eq!(at_epsilon.kind, ContactReadingKind::Gap);
    let below = ContactReading::from_signed_mm(-0.0011).expect("a finite reading");
    assert_eq!(below.kind, ContactReadingKind::Penetration);
}

#[test]
fn a_reading_carries_its_side_of_touch() {
    let penetration = ContactReading::from_signed_mm(-0.082).expect("a measured vertex");
    assert_eq!(penetration.kind, ContactReadingKind::Penetration);
    assert_eq!(
        penetration.magnitude_mm,
        f64::from(0.082_f32),
        "the magnitude is the widened f32 value"
    );

    let gap = ContactReading::from_signed_mm(0.15).expect("a measured vertex");
    assert_eq!(gap.kind, ContactReadingKind::Gap);
    assert_eq!(
        gap.magnitude_mm,
        f64::from(0.15_f32),
        "the magnitude is the widened f32 value"
    );

    let touching = ContactReading::from_signed_mm(-0.000_5).expect("a measured vertex");
    assert_eq!(touching.kind, ContactReadingKind::Gap);
    assert!(
        (touching.magnitude_mm - 0.000_5).abs() < 1e-9,
        "a sub-micron interference reads as a half-micrometre gap, not as a depth"
    );
}

#[test]
fn an_unmeasured_value_has_no_reading() {
    assert!(ContactReading::from_signed_mm(NO_CONTACT_MM).is_none());
    assert!(ContactReading::from_signed_mm(f32::NAN).is_none());
    assert!(is_no_contact(NO_CONTACT_MM));
    assert!(is_no_contact(f32::NAN));
    assert!(!is_no_contact(0.0), "exact touch is a measurement");
    assert!(
        !is_no_contact(FIELD_FAR_SENTINEL_MM),
        "the packing sentinel is a measured gap"
    );
}

#[test]
fn a_triangle_blends_its_corners_the_way_the_shader_does() {
    let values = [-0.2_f32, -0.1, 0.0];
    let indices = [0_u32, 1, 2];
    let middle = interpolate_field_at_triangle(&values, &indices, 0, [1.0 / 3.0; 3])
        .expect("a corner is measured");
    assert!(
        (f64::from(middle) + 0.1).abs() < 1e-6,
        "the centre of the triangle is the mean of its corners: {middle}"
    );

    let corner = interpolate_field_at_triangle(&values, &indices, 0, [1.0, 0.0, 0.0])
        .expect("a corner is measured");
    assert_eq!(corner, -0.2);

    let mixed_values = [NO_CONTACT_MM, -0.1, 0.0];
    let blended = interpolate_field_at_triangle(&mixed_values, &indices, 0, [0.5, 0.5, 0.0])
        .expect("two corners are measured");
    let expected = (FIELD_FAR_SENTINEL_MM - 0.1) / 2.0;
    assert!(
        (blended - expected).abs() < 1e-6,
        "an unmeasured corner enters as the finite sentinel: {blended} against {expected}"
    );
    assert!(blended.is_finite(), "a NaN here would poison the readout");
}

#[test]
fn a_nonfinite_barycentric_weight_is_skipped() {
    let values = [-0.2_f32, -0.1, 0.0];
    let indices = [0_u32, 1, 2];
    let blended = interpolate_field_at_triangle(&values, &indices, 0, [f64::NAN, 0.5, 0.5])
        .expect("two corners are measured");
    assert!(
        (blended + 0.05).abs() < 1e-6,
        "the NaN weight must not enter the blend: {blended}"
    );
}

#[test]
fn an_unmeasured_corner_with_zero_weight_does_not_enter_the_blend() {
    let values = [NO_CONTACT_MM, -0.1_f32, 0.0];
    let indices = [0_u32, 1, 2];
    let blended = interpolate_field_at_triangle(&values, &indices, 0, [0.0, 0.5, 0.5])
        .expect("two corners are measured");
    assert!(
        (blended + 0.05).abs() < 1e-6,
        "an unmeasured corner with no weight must not enter as the sentinel: {blended}"
    );
}

#[test]
fn a_missing_corner_reports_nothing_even_with_a_skipped_weight() {
    let values = [-0.2_f32, -0.1, 0.0];
    for weights in [[0.0, 0.5, 0.5], [f64::NAN, 0.5, 0.5]] {
        assert_eq!(
            interpolate_field_at_triangle(&values, &[0, 1, 9], 0, weights),
            None,
            "{weights:?} must not hide a missing corner"
        );
    }
}

#[test]
fn weights_that_do_not_sum_to_a_positive_value_report_nothing() {
    let values = [-0.2_f32, -0.1, 0.0];
    let indices = [0_u32, 1, 2];
    for weights in [[1.0, -1.0, 0.0], [1.0, -2.0, 0.0]] {
        assert_eq!(
            interpolate_field_at_triangle(&values, &indices, 0, weights),
            None,
            "{weights:?} leave no positive total"
        );
    }
}

#[test]
fn a_blend_that_overflows_reports_nothing() {
    assert_eq!(
        interpolate_field_at_triangle(&[f32::MAX, 0.0, 0.0], &[0, 1, 2], 0, [1e300, 1.0, 0.0]),
        None,
        "a non-finite blend must not reach a readout"
    );
    assert_eq!(
        interpolate_field_at_triangle(&[f32::MAX, 0.0, 0.0], &[0, 1, 2], 0, [2.0, -1.0, 0.0]),
        None,
        "a blend that narrows past the f32 range must not reach a readout"
    );
}

#[test]
fn a_triangle_with_nothing_measured_reports_nothing() {
    let values = [NO_CONTACT_MM, NO_CONTACT_MM, NO_CONTACT_MM];
    let indices = [0_u32, 1, 2];
    assert_eq!(
        interpolate_field_at_triangle(&values, &indices, 0, [1.0 / 3.0; 3]),
        None
    );
    assert_eq!(
        interpolate_field_at_triangle(&values, &indices, 7, [1.0; 3]),
        None
    );
    assert_eq!(
        interpolate_field_at_triangle(&values, &[9, 10, 11], 0, [1.0; 3]),
        None
    );
    assert_eq!(
        interpolate_field_at_triangle(&values, &indices, 0, [0.0, 0.0, 0.0]),
        None
    );
}

#[test]
fn an_extreme_triangle_index_reports_nothing_without_panicking() {
    let values = [-0.2, -0.1, 0.0];
    for triangle in [usize::MAX, usize::MAX / 3, usize::MAX / 3 + 1] {
        assert_eq!(
            interpolate_field_at_triangle(&values, &[0, 1, 2], triangle, [1.0 / 3.0; 3]),
            None
        );
    }
}

#[test]
fn a_missing_triangle_corner_reports_nothing() {
    assert_eq!(
        interpolate_field_at_triangle(&[-0.2, -0.1, 0.0], &[0, 1, 9], 0, [1.0 / 3.0; 3]),
        None,
        "a missing corner cannot be omitted from the measured triangle"
    );
}
