use occluview_i18n::Catalog;

#[test]
fn english_ui_scale_uses_a_decimal_point() {
    let text = Catalog::build("en")
        .expect("en catalog builds")
        .text("settings-scale-hint")
        .expect("message is present");
    assert!(text.contains("1.0"), "{text}");
    assert!(!text.contains("1,0"), "{text}");
}

#[test]
fn english_orientation_labels_name_surface_orientation() {
    let catalog = Catalog::build("en").expect("en catalog builds");
    for (id, expected) in [
        ("align-orientation-title", "Surface orientation must match"),
        ("align-orientation-match", "Surface orientation must match"),
        ("align-orientation-inverted", "Surface orientation must match when inverted"),
        ("align-orientation-ignored", "Surface orientation is ignored"),
    ] {
        let text = catalog.text(id).expect("message is present");
        assert_eq!(text, expected, "{id}");
        assert!(!text.contains("Surfaces orientation"), "{id}: {text}");
        assert!(!text.contains("shall"), "{id}: {text}");
    }
}
