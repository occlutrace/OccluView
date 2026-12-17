use super::*;
use crate::i18n::preference::UiLanguagePreference;

mod language_shots;

#[test]
fn unit_option_labels_follow_the_active_catalog() {
    let mut locale = LocaleManager::for_tests();
    locale.set_preference(UiLanguagePreference::Explicit("ru"));
    assert_eq!(locale.tr(unit_key(UnitDisplay::Millimeters)), "мм");
    assert_eq!(locale.tr(unit_key(UnitDisplay::Inches)), "дюйм");
}
