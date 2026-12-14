use super::AlignRoles;
use crate::ui::text::{shorten_tail, NAME_BUDGET};

fn test_locale() -> crate::i18n::LocaleManager {
    crate::i18n::LocaleManager::for_tests()
}

fn roles(implied: bool) -> AlignRoles {
    AlignRoles {
        moving: "lower.stl".to_owned(),
        fixed: "upper.stl".to_owned(),
        implied,
    }
}

#[test]
fn the_row_names_the_scan_that_moves_first() {
    // Names interpolate as data with Fluent bidi isolation marks.
    assert_eq!(
        roles(false).sentence(&test_locale()),
        "\u{2068}lower.stl\u{2069} → \u{2068}upper.stl\u{2069}"
    );
    assert!(roles(false).hint(&test_locale()).contains("lower.stl"));
    assert!(roles(false).hint(&test_locale()).contains("moves"));
}

#[test]
fn a_guess_admits_to_being_one() {
    let guessed = roles(true).sentence(&test_locale());
    assert!(
        guessed.contains("guess"),
        "the operator has to be told this is not their choice yet, got {guessed}"
    );
    assert!(roles(true).hint(&test_locale()).contains("first click decides"));
}

#[test]
fn a_long_name_keeps_the_part_that_tells_two_scans_apart() {
    let lower = shorten_tail("patient_2026_07_29_lower.stl");
    let upper = shorten_tail("patient_2026_07_29_upper.stl");
    assert_ne!(lower, upper, "both scans printed as the same name");
    assert!(lower.ends_with("lower.stl"), "got {lower}");
    assert!(upper.ends_with("upper.stl"), "got {upper}");
}

#[test]
fn every_name_fits_the_budget() {
    for name in [
        "",
        "a",
        "lower.stl",
        "exactly13char",
        "a_rather_long_scan_file_name.stl",
        "мандибула_нижняя_челюсть_скан.stl",
    ] {
        let shown = shorten_tail(name);
        assert!(
            shown.chars().count() <= NAME_BUDGET,
            "{name} came out as {shown}, {} characters",
            shown.chars().count()
        );
    }
}

#[test]
fn a_short_name_is_left_alone() {
    assert_eq!(shorten_tail("upper.stl"), "upper.stl");
    assert_eq!(shorten_tail("  upper.stl  "), "upper.stl");
}
