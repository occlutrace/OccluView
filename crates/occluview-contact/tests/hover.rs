//! Reading a value off the surface: the number, its unit, and the corner blend.
//! Below 0.9995 mm the readout shows whole micrometers; at or above it the unit is millimeters.

#![allow(clippy::expect_used, clippy::float_cmp)]

use occluview_contact::{
    format_contact_value, format_contact_value_in, interpolate_field_at_triangle, is_no_contact,
    ContactLengthUnit, ContactReading, ContactReadingKind, FIELD_FAR_SENTINEL_MM, NO_CONTACT_MM,
};

#[test]
fn a_readout_is_spelled_in_the_units_a_technician_writes() {
    assert_eq!(format_contact_value(0.082), "82 µm");
    assert_eq!(format_contact_value(0.0), "0 µm");
    assert_eq!(format_contact_value(0.999), "999 µm");
    assert_eq!(format_contact_value(1.25), "1.25 mm");
    assert_eq!(format_contact_value(2.0), "2.00 mm");
    assert_eq!(
        format_contact_value(f64::NAN),
        "-- µm",
        "an unmeasured value says so rather than printing a number it does not have"
    );
}

#[test]
fn the_micrometer_display_switches_to_millimeters_at_09995() {
    assert_eq!(
        format_contact_value(0.9994),
        "999 µm",
        "below the boundary the display stays in whole micrometers"
    );
    assert_eq!(
        format_contact_value(0.9995),
        "1.00 mm",
        "the boundary is already in millimeters"
    );
    assert_eq!(
        format_contact_value(0.9996),
        "1.00 mm",
        "above the boundary the display stays in millimeters"
    );
}

#[test]
fn the_inch_display_converts_millimeters_and_keeps_a_placeholder_for_missing_values() {
    assert_eq!(
        format_contact_value_in(25.4, ContactLengthUnit::Inches),
        "1.0000 in"
    );
    assert_eq!(
        format_contact_value_in(0.082, ContactLengthUnit::Inches),
        "0.0032 in"
    );
    assert_eq!(
        format_contact_value_in(f64::NAN, ContactLengthUnit::Inches),
        "-- in"
    );
    assert_eq!(
        format_contact_value_in(f64::INFINITY, ContactLengthUnit::Millimeters),
        "-- µm"
    );
}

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
    assert_eq!(format_contact_value(penetration.magnitude_mm), "82 µm");

    let gap = ContactReading::from_signed_mm(0.15).expect("a measured vertex");
    assert_eq!(gap.kind, ContactReadingKind::Gap);
    assert_eq!(format_contact_value(gap.magnitude_mm), "150 µm");

    let touching = ContactReading::from_signed_mm(-0.000_5).expect("a measured vertex");
    assert_eq!(touching.kind, ContactReadingKind::Gap);
    assert!(
        (touching.magnitude_mm - 0.000_5).abs() < 1e-9,
        "a sub-micron interference reads as a half-micrometre gap, not as a depth"
    );

    assert!(ContactReading::from_signed_mm(NO_CONTACT_MM).is_none());
    assert!(ContactReading::from_signed_mm(f32::NAN).is_none());
    assert!(is_no_contact(NO_CONTACT_MM));
    assert!(is_no_contact(f32::NAN));
    assert!(!is_no_contact(0.0), "exact touch is a measurement");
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
