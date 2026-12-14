#![allow(clippy::expect_used, clippy::unwrap_used)]

use occluview_i18n::Catalog;

fn german_catalog() -> Catalog {
    Catalog::build("de").expect("de catalog builds")
}

#[test]
fn german_control_modifier_is_always_strg_with_command_glyph() {
    let catalog = german_catalog();
    for id in [
        "help-hintline-align",
        "help-hint-sculpt-gentle-relax",
        "meshedit-sculpt-addremove-hint",
        "sculpt-armed-addremove",
    ] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains("Strg/⌘"), "{id}: {text}");
        assert!(!text.contains("Ctrl/"), "{id}: {text}");
        assert!(!text.contains("Cmd"), "{id}: {text}");
    }
}

#[test]
fn german_sculpt_error_uses_netz_with_correct_gender() {
    let text = german_catalog()
        .text("sculpt-nonuniform-scale")
        .expect("message is present");
    assert_eq!(text, "Sculpting benötigt ein gleichmäßig skaliertes Netz");
}

#[test]
fn german_ui_scale_uses_a_decimal_comma() {
    let text = german_catalog()
        .text("settings-scale-hint")
        .expect("message is present");
    assert!(text.contains("1,0"), "{text}");
    assert!(!text.contains("1.0"), "{text}");
}

#[test]
fn german_calls_a_layer_ebene() {
    let catalog = german_catalog();
    for id in [
        "layer-units-confirmed",
        "measure-units-unverified",
        "load-units-multiple",
    ] {
        let text = catalog.text(id).expect("message is present");
        assert!(
            text.contains("Ebene") || text.contains("Ebenen"),
            "{id}: {text}"
        );
        assert!(!text.contains("Schicht"), "{id}: {text}");
    }
}

#[test]
fn german_align_hints_use_the_button_name() {
    let catalog = german_catalog();
    for id in [
        "align-map-requires-refine",
        "align-status-measure-unavailable",
        "align-status-aligned",
    ] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains("Best-Fit-Matching"), "{id}: {text}");
        assert!(!text.contains("Best fit matching"), "{id}: {text}");
    }
}

#[test]
fn german_no_overlap_hint_names_either_surface() {
    let text = german_catalog()
        .text("contact-status-no-overlap-hint")
        .expect("message is present");
    assert!(text.contains("Auf keiner der beiden Flächen"), "{text}");
    assert!(!text.contains("Nichts auf beiden"), "{text}");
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
fn spanish_navigation_hints_use_one_mouse_button_vocabulary() {
    let catalog = Catalog::build("es").expect("es catalog builds");
    for id in [
        "help-hintline-navigation",
        "help-hintline-navigation-macos-pan",
        "help-hintline-navigation-macos-zoom",
    ] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains("BCM"), "{id}: {text}");
        assert!(!text.contains("MMB"), "{id}: {text}");
    }
}
