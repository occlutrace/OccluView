//! Catalog validator and rendering tests.

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};
use occluview_i18n::{Catalog, args};
use unic_langid::LanguageIdentifier;

use super::{
    SOURCES, contract_of, pseudo_catalog, select_shapes_match, validate_embedded, validate_sources,
};

#[test]
fn embedded_catalogs_satisfy_the_contract() {
    assert_eq!(validate_embedded(), Vec::<String>::new());
}

#[test]
fn keys_never_contain_dots() {
    // `Catalog::format` splits ids on the first `.` for `key.attribute`
    // lookup, so a dotted key could never resolve; the validator misses it.
    for (tag, source) in SOURCES {
        let contract = contract_of(source).expect("parses");
        for key in contract.entries.keys() {
            assert!(
                !key.contains('.'),
                "{tag}: dotted key '{key}' would never resolve"
            );
        }
    }
}

#[test]
fn validator_catches_drift() {
    let base = "hello = Hello { $name }\n";
    let missing_var = "hello = Hallo\n";
    let extra_key = "hello = Hallo { $name }\nextra = Extra\n";
    assert_eq!(
        validate_sources(&[("en", base), ("de", missing_var)]),
        vec!["de: missing variable '$name' in 'hello'".to_owned()]
    );
    assert_eq!(
        validate_sources(&[("en", base), ("de", extra_key)]),
        vec!["de: unused key 'extra'".to_owned()]
    );
}

#[test]
fn validator_rejects_broken_sources() {
    assert!(contract_of("hello = Hello { $name \n").is_err());
    assert!(contract_of("dup = A\ndup = B\n").is_err());
}

#[test]
fn validator_catches_flat_string_where_en_selects() {
    // A flat string has the same variable set; only the select shape catches it.
    let base = contract_of(
        "n = { $count ->\n    [one] { $count } thing\n   *[other] { $count } things\n}\n",
    )
    .expect("parses");
    let flat = contract_of("n = Stuff: { $count }\n").expect("parses");
    assert_eq!(base.entries["n"].select_shapes.len(), 1);
    assert_eq!(flat.entries["n"].select_shapes.len(), 0);
    assert_eq!(base.entries["n"].variables, flat.entries["n"].variables);
}

#[test]
fn validate_sources_reports_select_shape_drift() {
    let base = "n = { $count ->\n    [one] { $count } thing\n   *[other] { $count } things\n}\n";
    let flat = "n = Stuff: { $count }\n";
    assert_eq!(
        validate_sources(&[("en", base), ("de", flat)]),
        vec!["de: select-shape drift on 'n' (en [{\"one\", \"other\"}], de [])".to_owned()]
    );
}

#[test]
fn validator_catches_variant_name_drift() {
    // Shape compares variant names, not just the select count.
    let base = contract_of(
        "n = { $count ->\n    [one] { $count } thing\n   *[other] { $count } things\n}\n",
    )
    .expect("parses");
    let missing_many = contract_of(
        "n = { $count ->\n    [one] { $count } штука\n    [few] { $count } штуки\n   *[other] { $count } штук\n}\n",
    )
    .expect("parses");
    let full = contract_of(
        "n = { $count ->\n    [one] { $count } штука\n    [few] { $count } штуки\n    [many] { $count } штук\n   *[other] { $count } штук\n}\n",
    )
    .expect("parses");
    let base_shapes = &base.entries["n"].select_shapes;
    assert!(!select_shapes_match(
        "ru",
        base_shapes,
        &missing_many.entries["n"].select_shapes
    ));
    assert!(select_shapes_match(
        "ru",
        base_shapes,
        &full.entries["n"].select_shapes
    ));
    assert!(select_shapes_match(
        "de",
        base_shapes,
        &base.entries["n"].select_shapes
    ));
}

#[test]
fn english_seed_formats_with_variables() {
    let catalog = Catalog::build("en").expect("en builds");
    assert_eq!(catalog.tag(), "en");
    assert_eq!(
        catalog.text("app-window-title").as_deref(),
        Some("OccluView 3D Viewer")
    );
    let rendered = catalog
        .format("about-version", Some(&args(&[("version", "1.1.1")])))
        .expect("formats");
    // Fluent isolates interpolated variables with bidi marks.
    assert_eq!(rendered, "Version \u{2068}1.1.1\u{2069}");
}

#[test]
fn missing_variable_yields_none_for_fallback() {
    let catalog = Catalog::build("en").expect("en builds");
    assert_eq!(catalog.format("about-version", None), None);
    assert_eq!(catalog.text("no-such-key"), None);
}

#[test]
fn russian_plural_contract_is_expressible() {
    let source = "found = { $count ->\n    [one] Найден { $count } контакт\n    [few] Найдено { $count } контакта\n    [many] Найдено { $count } контактов\n   *[other] Найдено { $count } контактов\n}\n";
    let contract = contract_of(source).expect("parses");
    assert!(contract.entries["found"].variables.contains("count"));
    assert_eq!(contract.entries["found"].select_shapes.len(), 1);
    assert!(contract.entries["found"].select_shapes[0].contains("many"));
    let resource = FluentResource::try_new(source.to_owned()).expect("resource");
    let langid: LanguageIdentifier = "ru".parse().expect("langid");
    let mut bundle = FluentBundle::new(vec![langid]);
    bundle.add_resource(resource).expect("add");
    let message = bundle.get_message("found").expect("message");
    let pattern = message.value().expect("value");
    // Numbers carry bidi marks, so assert on the word forms.
    for (count, expected) in [
        // Trailing space: "Найден " is not a substring of "Найдено ".
        (1.0, "Найден "),
        (2.0, "контакта"),
        (5.0, "контактов"),
        (1.5, "контактов"),
    ] {
        let mut errors = Vec::new();
        let mut format_args = FluentArgs::new();
        format_args.set("count", FluentValue::from(count));
        let rendered = bundle.format_pattern(pattern, Some(&format_args), &mut errors);
        assert!(errors.is_empty());
        assert!(rendered.contains(expected), "{count} rendered {rendered}");
    }
}

#[test]
fn pseudo_locale_expands_and_brackets() {
    let pseudo = pseudo_catalog().expect("pseudo builds");
    let rendered = pseudo.text("settings-language-label").expect("renders");
    assert!(rendered.starts_with('⟦'));
    assert!(rendered.ends_with('⟧'));
    let plain = Catalog::build("en")
        .expect("en builds")
        .text("settings-language-label")
        .expect("renders");
    assert!(rendered.len() > plain.len());
    let version = pseudo
        .format("about-version", Some(&args(&[("version", "9.9")])))
        .expect("formats");
    assert!(version.contains("9.9"));
}
