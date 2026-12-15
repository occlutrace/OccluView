use crate::app_settings::UnitDisplay;
use crate::i18n::LocaleManager;

use super::{format_angle, format_length, format_mm};

#[test]
fn format_angle_is_one_decimal_and_never_nan() {
    let english = LocaleManager::for_tests();
    assert_eq!(format_angle(73.44, &english), "73.4°");
    assert_eq!(format_angle(90.0, &english), "90.0°");
    assert_eq!(format_angle(f64::NAN, &english), "n/a");
    assert_eq!(format_angle(f64::INFINITY, &english), "n/a");
}

#[test]
fn format_mm_is_two_decimals_and_never_nan() {
    let english = LocaleManager::for_tests();
    assert_eq!(format_mm(12.344, &english), "12.34 mm");
    assert_eq!(format_mm(0.0, &english), "0.00 mm");
    assert_eq!(format_mm(f64::NAN, &english), "n/a");
    assert_eq!(format_mm(f64::INFINITY, &english), "n/a");
}

#[test]
fn a_reading_uses_the_catalog_decimal_separator() {
    assert_eq!(
        format_mm(0.05, &LocaleManager::for_tests_in(&["de"])),
        "0,05 mm"
    );
    assert_eq!(
        format_mm(0.05, &LocaleManager::for_tests_in(&["ru"])),
        "0,05 мм"
    );
}

#[test]
fn format_length_reads_inches_with_three_decimals_and_non_finite_as_na() {
    let english = LocaleManager::for_tests();
    assert_eq!(
        format_length(25.4, UnitDisplay::Inches, &english),
        "1.000 in"
    );
    assert_eq!(
        format_length(25.4, UnitDisplay::Millimeters, &english),
        "25.40 mm"
    );
    assert_eq!(
        format_length(12.7, UnitDisplay::Inches, &english),
        "0.500 in"
    );
    assert_eq!(
        format_length(f64::NAN, UnitDisplay::Inches, &english),
        "n/a"
    );
    assert_eq!(
        format_length(f64::INFINITY, UnitDisplay::Inches, &english),
        "n/a"
    );
}
