//! Readout formatting for contact magnitudes: the micrometer and millimeter
//! thresholds, inch conversion, and placeholders for missing values.

use occluview_contact::{
    ContactLengthUnit, ContactReadoutText, format_contact_value_in as contact_in,
};
use occluview_i18n::NumberFormat;

fn text() -> ContactReadoutText {
    ContactReadoutText {
        micrometers: "µm".to_owned(),
        millimeters: "mm".to_owned(),
        inches: "in".to_owned(),
        numbers: NumberFormat::for_tag("en"),
    }
}

fn format_contact_value(magnitude_mm: f64) -> String {
    contact_in(magnitude_mm, ContactLengthUnit::Millimeters, &text())
}

fn format_contact_value_in(magnitude_mm: f64, unit: ContactLengthUnit) -> String {
    contact_in(magnitude_mm, unit, &text())
}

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
fn the_millimeter_unit_keeps_the_micrometer_switch() {
    assert_eq!(
        format_contact_value_in(0.082, ContactLengthUnit::Millimeters),
        "82 µm"
    );
    assert_eq!(
        format_contact_value_in(1.25, ContactLengthUnit::Millimeters),
        "1.25 mm"
    );
}

#[test]
fn the_micrometer_display_rounds_to_the_nearest_micrometer() {
    assert_eq!(format_contact_value(0.0826), "83 µm");
    assert_eq!(format_contact_value(0.0006), "1 µm");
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
fn negative_magnitudes_keep_the_unit_threshold_and_drop_a_rounded_zero_sign() {
    assert_eq!(format_contact_value(-0.082), "-82 µm");
    assert_eq!(format_contact_value(-1.25), "-1.25 mm");
    assert_eq!(format_contact_value(-0.0001), "0 µm");
    assert_eq!(format_contact_value(-0.0), "0 µm");
    assert_eq!(
        format_contact_value_in(-25.4, ContactLengthUnit::Inches),
        "-1.0000 in"
    );
    assert_eq!(
        format_contact_value_in(-0.0001, ContactLengthUnit::Inches),
        "0.0000 in"
    );
}
