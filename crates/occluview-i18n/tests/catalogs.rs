#![expect(
    clippy::expect_used,
    reason = "test lookups panic when an embedded catalog or message is missing"
)]

//! Copy checks for the embedded Fluent catalogs.
//!
//! These tests pin the wording that a key-parity check does not cover: terminology,
//! grammatical agreement, second-person register, keyboard and mouse names,
//! decimal separators, and typographic apostrophes. Change a message and its
//! test together. `en.ftl` is canonical, and the app build script rejects a
//! catalog whose keys differ from English.

use occluview_i18n::{Catalog, args};

#[path = "catalogs/english.rs"]
mod english;
#[path = "catalogs/french.rs"]
mod french;
#[path = "catalogs/german.rs"]
mod german;
#[path = "catalogs/italian_brazilian.rs"]
mod italian_brazilian;
#[path = "catalogs/russian.rs"]
mod russian;
#[path = "catalogs/spanish.rs"]
mod spanish;
#[path = "catalogs/spanish_french.rs"]
mod spanish_french;

fn mentions_word(text: &str, word: &str) -> bool {
    text.split(|c: char| !c.is_alphabetic()).any(|token| token == word)
}

/// Remove the bidi isolation marks Fluent inserts around placeables.
fn strip_bidi_isolation(text: String) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

#[test]
fn refine_remeasure_status_names_the_refine_control() {
    let reason = [("reason", "R")];
    let spanish = Catalog::build("es")
        .expect("es catalog builds")
        .format("align-status-remeasure", Some(&args(&reason)))
        .expect("message is present");
    assert!(spanish.contains("ejecuta Ajuste fino"), "{spanish}");
    assert!(!spanish.contains("el ajuste fino"), "{spanish}");
    let french = Catalog::build("fr")
        .expect("fr catalog builds")
        .format("align-status-remeasure", Some(&args(&reason)))
        .expect("message is present");
    assert!(french.contains("relancer Ajustement fin"), "{french}");
    assert!(!french.contains("l’ajustement fin"), "{french}");
}

#[test]
fn settings_changed_status_uses_the_localized_matching_term() {
    for (tag, term) in [("es", "coincidencia"), ("fr", "correspondance")] {
        let catalog = Catalog::build(tag).expect("catalog builds");
        let text = catalog
            .text("align-status-settings-changed")
            .expect("message is present");
        let lower = text.to_lowercase();
        assert!(lower.contains(term), "{tag}: {text}");
        assert!(!lower.contains("matching"), "{tag}: {text}");
    }
}

#[test]
fn french_pose_refused_status_names_a_finished_fit() {
    let text = Catalog::build("fr")
        .expect("fr catalog builds")
        .text("align-status-pose-refused")
        .expect("message is present");
    assert!(text.contains("Ajustement terminé"), "{text}");
    assert!(!text.contains("Ajustement fini"), "{text}");
}
