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

use self::german::german_catalog;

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

fn assert_off_state_is_translated(tag: &'static str, translated: &str) {
    let catalog = Catalog::build(tag).expect("catalog builds");
    for id in [
        "meshedit-limit-drag-hint",
        "sculpt-off",
        "sculpt-object-off",
    ] {
        let text = catalog.text(id).expect("message is present");
        let lower = text.to_lowercase();
        assert!(!mentions_word(&lower, "off"), "{tag} {id}: {text}");
        assert!(lower.contains(translated), "{tag} {id}: {text}");
    }
}

/// Remove the bidi isolation marks Fluent inserts around placeables.
fn strip_bidi_isolation(text: String) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

fn assert_no_ascii_apostrophes(source: &str) {
    for line in source.lines() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        assert!(!line.contains('\''), "{line}");
    }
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
fn contact_copy_describes_depth_not_force() {
    let english = Catalog::build("en").expect("en catalog builds");
    let german = german_catalog();

    let marks = english
        .text("contact-mode-marks-hint")
        .expect("message is present");
    assert!(marks.contains("contact depth"), "{marks}");
    assert!(!marks.contains("how hard"), "{marks}");

    let flatten = english
        .text("contact-flatten-hint")
        .expect("message is present");
    assert!(flatten.contains("depth distribution"), "{flatten}");
    assert!(!flatten.contains("force"), "{flatten}");

    let marks = german
        .text("contact-mode-marks-hint")
        .expect("message is present");
    assert!(marks.contains("Kontakttiefe"), "{marks}");
    assert!(!marks.contains("Stärke"), "{marks}");

    let flatten = german
        .text("contact-flatten-hint")
        .expect("message is present");
    assert!(flatten.contains("Tiefenverteilung"), "{flatten}");
    assert!(!flatten.contains("Kraft"), "{flatten}");
}

#[test]
fn english_and_german_contact_copy_avoid_physical_load_terms() {
    for (tag, label, readout, hint_fragment) in [
        ("en", "red at", "depth", "reaches red"),
        ("de", "rot bei", "Tiefe", "Rot erreicht"),
    ] {
        let catalog = Catalog::build(tag).expect("catalog builds");
        let load_label = catalog
            .text("contact-load-label")
            .expect("message is present");
        assert_eq!(load_label, label, "{tag}");
        let load_readout = catalog
            .text("contact-readout-load")
            .expect("message is present");
        assert_eq!(load_readout, readout, "{tag}");
        let load_hint = catalog
            .text("contact-load-hint")
            .expect("message is present");
        assert!(load_hint.contains(hint_fragment), "{tag}: {load_hint}");
        for id in [
            "contact-mode-approach-hint",
            "contact-load-hint",
            "help-hintline-contacts",
            "help-hint-contacts-move-the-depth-the-ramp-calls-fully-loaded",
        ] {
            let text = catalog
                .text(id)
                .expect("message is present")
                .to_lowercase();
            for banned in ["load", "heavy", "belast"] {
                assert!(!text.contains(banned), "{tag} {id}: {text}");
            }
        }
    }
}
