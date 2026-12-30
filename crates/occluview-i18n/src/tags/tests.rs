use super::*;

#[test]
fn required_mapping_table() {
    let cases: &[(&[&str], &str)] = &[
        (&["ru-RU"], "ru"),
        (&["ru_Cyrl_RU"], "ru"),
        (&["ru_RU.UTF-8"], "ru"),
        (&["de_DE@euro"], "de"),
        (&["ru"], "ru"),
        (&["de-DE"], "de"),
        (&["de-AT"], "de"),
        (&["de-CH"], "de"),
        (&["es-ES"], "es"),
        (&["es-MX"], "es"),
        (&["es-419"], "es"),
        (&["fr-FR"], "fr"),
        (&["fr-CA"], "fr"),
        (&["it-IT"], "it"),
        (&["it-CH"], "it"),
        (&["pt-BR"], "pt-BR"),
        (&["pt"], "en"),
        (&["pt-PT"], "en"),
        (&["pt-AO"], "en"),
        (&["zh-Hans"], "zh-Hans"),
        (&["zh-CN"], "zh-Hans"),
        (&["zh-SG"], "zh-Hans"),
        (&["zh-Hans-CN"], "zh-Hans"),
        (&["zh-Hant"], "en"),
        (&["zh-TW"], "en"),
        (&["zh-HK"], "en"),
        (&["zh-MO"], "en"),
        (&["zh"], "en"),
        (&["ja-JP"], "ja"),
        (&["ko-KR"], "ko"),
        (&["en-US"], "en"),
        (&["en-GB"], "en"),
        (&["de-DE-u-co-phonebk"], "de"),
        (&["en-US-u-va-posix"], "en"),
        (&["xx-YY"], "en"),
        (&[""], "en"),
        (&["C"], "en"),
        (&["POSIX"], "en"),
        (&["posix"], "en"),
        (&["x-private"], "en"),
        (&["not a locale!!"], "en"),
    ];
    for (preferred, expected) in cases {
        assert_eq!(resolve(preferred), *expected, "input: {preferred:?}");
    }
}

#[test]
fn preferred_list_falls_through_to_next_item() {
    assert_eq!(resolve(&["pt-PT", "de-DE"]), "de");
    assert_eq!(resolve(&["en-US", "de-DE"]), "en");
    assert_eq!(resolve(&["zh-TW", "ja-JP"]), "ja");
    assert_eq!(resolve(&["xx", "fr-CA"]), "fr");
    assert_eq!(resolve(&["pt-PT", "zh-Hant"]), "en");
}

#[test]
fn colon_separated_members_are_tried_in_order() {
    assert_eq!(resolve(&["pt-PT:de-DE"]), "de");
    assert_eq!(resolve(&["zh-Hant:ja-JP"]), "ja");
    assert_eq!(resolve(&["de-DE:ja-JP"]), "de");
    assert_eq!(resolve(&["pt-PT", "zh-Hant:fr-CA"]), "fr");
}

#[test]
fn manual_override_validation() {
    assert_eq!(validate_explicit("auto"), None);
    assert_eq!(validate_explicit("ru"), Some("ru"));
    assert_eq!(validate_explicit("pt-BR"), Some("pt-BR"));
    assert_eq!(validate_explicit("ZH-hans"), Some("zh-Hans"));
    assert_eq!(validate_explicit("pt-PT"), None);
    assert_eq!(validate_explicit("klingon"), None);
    assert_eq!(validate_explicit(""), None);
}

fn assert_canonicalize_normalizes_suffixes() {
    assert_eq!(canonicalize("ru_RU.UTF-8"), Some("ru-RU".to_owned()));
    assert_eq!(canonicalize("de_DE@euro"), Some("de-DE".to_owned()));
    assert_eq!(canonicalize("zh-hans-cn"), Some("zh-Hans-CN".to_owned()));
    assert_eq!(canonicalize("en-US-u-va-posix"), Some("en-US".to_owned()));
    assert_eq!(
        canonicalize("en-US-u-va-posix-x-twain"),
        Some("en-US".to_owned())
    );
    assert_eq!(canonicalize("en-x-private"), Some("en".to_owned()));
}

fn assert_canonicalize_rejects_invalid_extension_suffixes() {
    assert_eq!(canonicalize("en-US-u-!!!"), None);
    assert_eq!(canonicalize("en-US-u-va-123456789"), None);
    assert_eq!(canonicalize("en-US-!-va"), None);
    assert_eq!(canonicalize("en-US-u-va-x"), None);
    assert_eq!(canonicalize("en-US-a-b"), None);
    assert_eq!(canonicalize("de-1"), None);
    assert_eq!(canonicalize("en-US-u"), None);
    assert_eq!(canonicalize(""), None);
    assert_eq!(canonicalize("-de"), None);
    assert_eq!(canonicalize("de-"), None);
}

fn assert_canonicalize_rejects_invalid_tags() {
    assert_eq!(canonicalize("de--DE"), None);
    assert_eq!(canonicalize("C"), None);
    assert_eq!(canonicalize("POSIX"), None);
    assert_eq!(canonicalize("x-private"), None);
    assert_eq!(canonicalize("de-abcdefghi"), None);
    let long = format!("de{}", "-DE-1901".repeat(5));
    assert_eq!(canonicalize(&long), None);
    assert_eq!(canonicalize("dé"), None);
}

#[test]
fn canonicalize_normalizes_suffixes_and_rejects_malformed_tags() {
    assert_canonicalize_normalizes_suffixes();
    assert_canonicalize_rejects_invalid_extension_suffixes();
    assert_canonicalize_rejects_invalid_tags();
}

#[test]
fn canonicalize_rejects_shape_invalid_subtags() {
    assert_eq!(
        canonicalize("en-US-GB"),
        None,
        "two region subtags are shape-invalid"
    );
    assert_eq!(
        canonicalize("en-US-Latn"),
        None,
        "a script after a region is shape-invalid"
    );
    assert_eq!(
        canonicalize("en-ab1c"),
        None,
        "a four-character variant must start with a digit"
    );
}

#[test]
fn audit_i18n_066_1_duplicate_extension_singleton_rejected() {
    // RFC 5646 section 2.2.6 rule 3: "en-a-bbb-a-ccc" is invalid because
    // the extension singleton 'a' appears twice.
    assert_eq!(canonicalize("en-a-bbb-a-ccc"), None);
    assert_eq!(canonicalize("en-u-ca-gregory-U-nu-latn"), None);
}
