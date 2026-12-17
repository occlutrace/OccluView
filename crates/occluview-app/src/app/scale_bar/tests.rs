use super::*;

#[test]
fn scale_bar_suffix_follows_the_active_catalog() {
    let locale = LocaleManager::for_tests_in(&["ru"]);
    assert_eq!(
        scale_bar_unit_suffix(UnitDisplay::Millimeters, &locale),
        "мм"
    );
    assert_eq!(scale_bar_unit_suffix(UnitDisplay::Inches, &locale), "дюйм");
}
