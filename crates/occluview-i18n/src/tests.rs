use super::*;

#[test]
fn decimal_separator_follows_the_catalog() {
    for (tag, expected) in [("en", "0.05"), ("de", "0,05"), ("ru", "0,05")] {
        assert_eq!(
            NumberFormat::for_tag(tag).decimal(0.05, 2),
            expected,
            "tag {tag}"
        );
    }
}

#[test]
fn grouping_separator_follows_the_catalog() {
    assert_eq!(NumberFormat::for_tag("en").grouped(1_240), "1,240");
    assert_eq!(NumberFormat::for_tag("de").grouped(1_240), "1.240");
    assert_eq!(NumberFormat::for_tag("ru").grouped(1_240), "1\u{00A0}240");
    assert_eq!(NumberFormat::for_tag("fr").grouped(1_240), "1\u{202F}240");
    assert_eq!(NumberFormat::for_tag("pt-BR").grouped(1_240), "1.240");
    assert_eq!(NumberFormat::for_tag("en").grouped(86), "86");
}

#[test]
fn regional_tags_keep_their_language_separators() {
    assert_eq!(NumberFormat::for_tag("de-DE"), NumberFormat::for_tag("de"));
    assert_eq!(NumberFormat::for_tag("fr-CA"), NumberFormat::for_tag("fr"));
    assert_eq!(NumberFormat::for_tag("ru-RU"), NumberFormat::for_tag("ru"));
}

#[test]
fn a_negative_value_keeps_its_sign_and_groups_its_digits() {
    assert_eq!(NumberFormat::for_tag("de").decimal(-1234.5, 1), "-1.234,5");
}

#[test]
fn negative_value_rounding_to_zero_omits_the_sign() {
    assert_eq!(NumberFormat::for_tag("en").decimal(-0.001, 2), "0.00");
    assert_eq!(NumberFormat::for_tag("de").decimal(-0.001, 2), "0,00");
}

#[test]
fn the_catalog_reports_its_own_separators() {
    let catalog = Catalog::build("de").expect("de builds");
    assert_eq!(catalog.number_format(), NumberFormat::for_tag("de"));
}

#[test]
fn embedded_tag_lists_agree_and_every_catalog_parses() {
    let mut source_tags: Vec<&str> = EMBEDDED_SOURCES.iter().map(|(tag, _)| *tag).collect();
    source_tags.sort_unstable();
    let mut declared = EMBEDDED_TAGS.to_vec();
    declared.sort_unstable();
    assert_eq!(
        source_tags, declared,
        "EMBEDDED_TAGS and EMBEDDED_SOURCES disagree"
    );
    for tag in EMBEDDED_TAGS {
        assert!(Catalog::build(tag).is_ok(), "{tag} does not parse");
    }
}

#[test]
fn attribute_ids_select_the_attribute_value() {
    let source = "greeting = Hello\n    .short = Hi\n";
    let catalog = Catalog::from_source("en", source).expect("fixture parses");
    assert_eq!(catalog.text("greeting").as_deref(), Some("Hello"));
    assert_eq!(catalog.text("greeting.short").as_deref(), Some("Hi"));
    assert_eq!(catalog.text("greeting.missing"), None);
}

#[test]
fn unshipped_known_tags_render_english() {
    let german = LocalizedCatalog::for_tag("de-DE");
    assert_eq!(
        german.text("settings-language-label").as_deref(),
        Some("Sprache")
    );
    let japanese = LocalizedCatalog::for_tag("ja");
    assert_eq!(
        japanese.text("settings-language-label").as_deref(),
        Some("Language")
    );
}

#[test]
fn fallback_catalog_is_built_once() {
    test_support::reset_catalog_builds();
    drop(LocalizedCatalog::for_tag("en"));
    assert_eq!(test_support::catalog_builds(), 1);

    let before_german = test_support::catalog_builds();
    drop(LocalizedCatalog::for_tag("de"));
    assert_eq!(test_support::catalog_builds() - before_german, 2);
}

#[test]
fn zero_fraction_digits_omit_the_decimal_separator() {
    assert_eq!(NumberFormat::for_tag("en").decimal(1234.0, 0), "1,234");
    assert_eq!(NumberFormat::for_tag("de").decimal(1234.0, 0), "1.234");
}

#[test]
fn negative_zero_renders_without_a_sign() {
    assert_eq!(NumberFormat::for_tag("en").decimal(-0.0, 2), "0.00");
    assert_eq!(NumberFormat::for_tag("de").decimal(-0.0, 2), "0,00");
}

#[test]
fn non_finite_values_render_without_separators() {
    let format = NumberFormat::for_tag("en");
    assert_eq!(format.decimal(f64::NAN, 2), "NaN");
    assert_eq!(format.decimal(f64::INFINITY, 2), "inf");
    assert_eq!(format.decimal(f64::NEG_INFINITY, 2), "-inf");
}

#[test]
fn format_returns_none_when_a_variable_is_missing() {
    let source = "counted = { $count } items\n";
    let catalog = Catalog::from_source("en", source).expect("fixture parses");
    assert_eq!(catalog.text("counted"), None);
    let params = args(&[("count", "3")]);
    let rendered = catalog
        .format("counted", Some(&params))
        .expect("message renders");
    assert!(rendered.contains("items"), "{rendered}");
}

#[test]
fn invalid_tags_and_sources_are_rejected() {
    assert!(Catalog::build("xx").is_err());
    assert!(Catalog::from_source("not a tag", "key = value\n").is_err());
    assert!(Catalog::from_source("en", "key = { $unclosed\n").is_err());
}

#[test]
fn catalog_errors_keep_the_existing_message_text() {
    let missing = Catalog::build("xx").err().expect("missing tag fails");
    assert_eq!(missing.to_string(), "no embedded catalog for 'xx'");
    assert!(matches!(
        missing,
        CatalogError::MissingEmbedded { tag: "xx" }
    ));

    let bad_tag = Catalog::from_source("not a tag", "key = value\n")
        .err()
        .expect("invalid tag fails");
    assert_eq!(bad_tag.to_string(), "bad tag 'not a tag'");
    assert!(matches!(
        bad_tag,
        CatalogError::InvalidTag { tag: "not a tag" }
    ));

    let parse = Catalog::from_source("en", "key = { $unclosed\n")
        .err()
        .expect("invalid source fails");
    assert!(matches!(parse, CatalogError::Parse { .. }));
    assert!(!parse.to_string().is_empty());

    let resource = CatalogError::Resource {
        errors: "resource could not be added".to_string(),
    };
    assert_eq!(resource.to_string(), "resource could not be added");
    assert!(matches!(resource, CatalogError::Resource { .. }));
}

#[test]
fn empty_fallback_has_the_fallback_tag_and_no_messages() {
    let fallback = Catalog::empty_fallback();
    assert_eq!(fallback.tag(), tags::FALLBACK_TAG);
    assert_eq!(fallback.number_format(), NumberFormat::for_tag("en"));
    assert_eq!(fallback.text("app-window-title"), None);
}
