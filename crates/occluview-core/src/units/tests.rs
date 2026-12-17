use super::*;

#[test]
fn new_returns_the_value_it_was_given() {
    assert_eq!(Millimeters::new(12.5).as_mm(), 12.5);
}

#[test]
fn one_meter_is_one_thousand_millimeters() {
    assert!((Millimeters::from_meters(1.0).as_mm() - 1000.0).abs() < 1e-3);
}

#[test]
fn one_inch_is_twenty_five_point_four_millimeters() {
    assert!((Millimeters::from_inches(1.0).as_mm() - 25.4).abs() < 1e-3);
}

#[test]
fn add_and_sub_combine_lengths() {
    let a = Millimeters::new(10.0);
    let b = Millimeters::new(3.0);
    assert_eq!((a + b).as_mm(), 13.0);
    assert_eq!((a - b).as_mm(), 7.0);
}

#[test]
fn zero_is_the_additive_identity() {
    assert_eq!(Millimeters::ZERO.as_mm(), 0.0);
    assert_eq!((Millimeters::new(7.5) + Millimeters::ZERO).as_mm(), 7.5);
}

#[test]
fn display_is_millimetric() {
    assert_eq!(format!("{}", Millimeters::new(0.5)), "0.500 mm");
}

#[test]
fn assumed_millimeters_reports_unitless_unscaled() {
    let policy = UnitInterpretation::assumed_millimeters();
    assert_eq!(policy.declared, SourceUnit::Unitless);
    assert_eq!(policy.scale_to_mm, 1.0);
    assert_eq!(policy.confidence, UnitConfidence::AssumedMillimeters);
}

#[test]
fn assumed_millimeters_display_names_the_unitless_assumption() {
    assert_eq!(
        format!("{}", UnitInterpretation::assumed_millimeters()),
        "millimeters (assumed; unitless format)"
    );
}

#[test]
fn ambiguous_gltf_keeps_coordinates_and_says_so() {
    let policy = UnitInterpretation::ambiguous_gltf();
    assert_eq!(policy.declared, SourceUnit::Meters);
    assert_eq!(policy.scale_to_mm, 1.0);
    assert_eq!(policy.confidence, UnitConfidence::Ambiguous);
    assert!(format!("{policy}").starts_with("ambiguous:"));
}

#[test]
fn ambiguous_display_names_the_declared_unit_in_lowercase() {
    let policy = UnitInterpretation {
        declared: SourceUnit::Meters,
        scale_to_mm: 1.0,
        confidence: UnitConfidence::Ambiguous,
    };
    assert_eq!(
        format!("{policy}"),
        "ambiguous: declares meters, coordinates kept as-is"
    );
}

#[test]
fn certain_meters_display_states_the_scale() {
    let policy = UnitInterpretation {
        declared: SourceUnit::Meters,
        scale_to_mm: 1000.0,
        confidence: UnitConfidence::Certain,
    };
    assert_eq!(format!("{policy}"), "meters (x1000 to mm)");
}

#[test]
fn certain_millimeters_display_without_a_scale() {
    let policy = UnitInterpretation {
        declared: SourceUnit::Millimeters,
        scale_to_mm: 1.0,
        confidence: UnitConfidence::Certain,
    };
    assert_eq!(format!("{policy}"), "millimeters");
}

#[test]
fn source_unit_scale_table() {
    assert_eq!(SourceUnit::Millimeters.millimeters_per_unit(), Some(1.0));
    assert_eq!(SourceUnit::Meters.millimeters_per_unit(), Some(1000.0));
    assert_eq!(SourceUnit::Unitless.millimeters_per_unit(), None);
}

#[test]
fn operator_confirmed_display_states_the_applied_scale() {
    let meters = UnitInterpretation {
        declared: SourceUnit::Meters,
        scale_to_mm: 1000.0,
        confidence: UnitConfidence::ConfirmedByOperator,
    };
    let millimeters = UnitInterpretation {
        declared: SourceUnit::Meters,
        scale_to_mm: 1.0,
        confidence: UnitConfidence::ConfirmedByOperator,
    };

    assert_eq!(format!("{meters}"), "operator confirmed (x1000 to mm)");
    assert_eq!(format!("{millimeters}"), "operator confirmed (x1 to mm)");
}
