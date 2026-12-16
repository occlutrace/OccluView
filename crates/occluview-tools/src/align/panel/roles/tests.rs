use super::AlignRoles;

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
    assert!(
        roles(true)
            .hint(&test_locale())
            .contains("first click decides")
    );
}
