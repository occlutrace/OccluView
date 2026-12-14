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
