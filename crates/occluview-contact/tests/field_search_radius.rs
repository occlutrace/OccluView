//! Search radius setting tests: the gap gate, fallback radius, and widened reach.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::float_cmp,
    reason = "search radius tests unwrap fixtures and compare exact values"
)]

mod support;

use occluview_contact::{ContactSettings, NO_CONTACT_MM, SEARCH_RADIUS_MM};
use support::{field, field_with, plate};

#[test]
fn the_search_radius_setting_gates_gaps_and_widens_the_reach() {
    let subject = plate((2.0, 2.0, 4, 4, 0.0, false));
    let near = plate((5.0, 5.0, 10, 10, -0.1, false));

    let narrow = field_with(
        &subject,
        &near,
        ContactSettings {
            search_radius_mm: 0.05,
            ..ContactSettings::default()
        },
    );
    assert!(
        narrow
            .subject_signed_mm
            .iter()
            .all(|value| *value == NO_CONTACT_MM),
        "a 0.05 mm gate must not report a 0.1 mm gap"
    );

    let fallback = field_with(
        &subject,
        &near,
        ContactSettings {
            search_radius_mm: 0.0,
            ..ContactSettings::default()
        },
    );
    assert!(
        fallback
            .subject_signed_mm
            .iter()
            .all(|value| (f64::from(*value) - 0.1).abs() < 1e-4),
        "a non-positive setting falls back to the default radius"
    );

    let far = plate((5.0, 5.0, 10, 10, -1.0, false));
    let default = field(&subject, &far);
    assert!(
        default
            .subject_signed_mm
            .iter()
            .all(|value| *value == NO_CONTACT_MM),
        "one millimetre is out of the default reach"
    );
    let wide = field_with(
        &subject,
        &far,
        ContactSettings {
            search_radius_mm: 1.5,
            ..ContactSettings::default()
        },
    );
    assert!(
        wide.subject_signed_mm
            .iter()
            .all(|value| (f64::from(*value) - 1.0).abs() < 1e-4),
        "a larger setting widens the search reach"
    );
}

#[test]
fn a_negative_or_nonfinite_search_radius_uses_the_default() {
    let subject = plate((2.0, 2.0, 4, 4, 0.0, false));
    let antagonist = plate((5.0, 5.0, 10, 10, -0.1, false));
    for radius in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let measured = field_with(
            &subject,
            &antagonist,
            ContactSettings {
                search_radius_mm: radius,
                ..ContactSettings::default()
            },
        );
        assert!(
            measured
                .subject_signed_mm
                .iter()
                .all(|value| (f64::from(*value) - 0.1).abs() < 1e-4),
            "radius {radius} must fall back to the default"
        );
    }
}

#[test]
fn a_penetration_beyond_the_search_radius_is_measured_whatever_the_setting() {
    let subject = plate((2.0, 2.0, 4, 4, 0.0, false));
    let above = plate((5.0, 5.0, 10, 10, 0.7, false));

    let default = field(&subject, &above);
    assert!(
        default
            .subject_signed_mm
            .iter()
            .all(|value| (f64::from(*value) + 0.7).abs() < 1e-4),
        "0.7 mm of penetration reads 0.7 mm at the default {SEARCH_RADIUS_MM} mm radius: {:?}",
        default.subject_signed_mm
    );

    let wide = field_with(
        &subject,
        &above,
        ContactSettings {
            search_radius_mm: 1.0,
            ..ContactSettings::default()
        },
    );
    assert!(
        wide.subject_signed_mm
            .iter()
            .all(|value| (f64::from(*value) + 0.7).abs() < 1e-4),
        "a 1.0 mm setting reaches the 0.7 mm penetration"
    );
    assert_eq!(
        wide.diagnostics.subject_penetrating,
        u32::try_from(subject.vertex_count()).unwrap(),
        "every vertex is counted as penetrating"
    );
}

#[test]
fn a_small_gap_gate_does_not_hide_deeper_penetration() {
    let subject = plate((2.0, 2.0, 4, 4, 0.0, false));
    let above = plate((5.0, 5.0, 10, 10, 0.1, false));
    let measured = field_with(
        &subject,
        &above,
        ContactSettings {
            search_radius_mm: 0.05,
            ..ContactSettings::default()
        },
    );

    assert!(
        measured
            .subject_signed_mm
            .iter()
            .all(|value| (f64::from(*value) + 0.1).abs() < 1e-4),
        "0.05 mm gate still searches penetration to {SEARCH_RADIUS_MM} mm"
    );
    assert_eq!(
        measured.diagnostics.subject_penetrating,
        u32::try_from(subject.vertex_count()).unwrap()
    );
}
