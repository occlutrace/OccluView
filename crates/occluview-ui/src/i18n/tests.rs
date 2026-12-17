//! Tests for locale resolution, message rendering and shortcut formatting.

#![allow(
    clippy::expect_used,
    reason = "test setup expects fixed catalog renders and temp directories"
)]

use super::catalog::args;
use super::os::OsLocaleSource;
use super::*;

mod font_coverage;

pub(super) struct Fixed(pub(super) Vec<&'static str>);

impl OsLocaleSource for Fixed {
    fn preferred_languages(&self) -> Vec<String> {
        self.0.iter().map(|item| (*item).to_owned()).collect()
    }
}

#[test]
fn localized_shortcuts_use_the_host_command_modifier() {
    let (mut manager, _) = LocaleManager::startup(None, &Fixed(vec!["en"]));
    for tag in ["en", "de", "es", "fr", "it", "pt-BR", "ru"] {
        manager.set_preference(UiLanguagePreference::Explicit(tag));
        let hint = manager.tr(crate::i18n::message_id!("help-hintline-align"));
        if cfg!(target_os = "macos") {
            assert!(
                hint.contains('⌘'),
                "{tag} hint did not show Command: {hint}"
            );
            assert!(!hint.contains("Ctrl"), "{tag} hint retained Ctrl: {hint}");
            assert!(!hint.contains("Strg"), "{tag} hint retained Strg: {hint}");
        } else {
            assert!(
                hint.contains("Ctrl") || hint.contains("Strg"),
                "{tag} hint lost its PC modifier: {hint}"
            );
            assert!(!hint.contains('⌘'), "{tag} hint showed a Mac glyph: {hint}");
        }
    }
}

#[test]
fn mac_command_modifier_is_not_doubled() {
    assert_eq!(
        platform_shortcut_text_for("Strg/⌘+Ziehen", true),
        "⌘+Ziehen"
    );
    assert_eq!(platform_shortcut_text_for("Strg+Rad", true), "⌘+Rad");
    assert_eq!(
        platform_shortcut_text_for("Ctrl/Command+drag", true),
        "⌘+drag"
    );
    assert_eq!(platform_shortcut_text_for("Ctrl/⌘+Shift", true), "⌘+Shift");
    assert_eq!(
        platform_shortcut_text_for("Ctrl/⌘+Ziehen", true),
        "⌘+Ziehen"
    );
}

#[test]
fn non_mac_shortcut_text_collapses_command_pairs() {
    assert_eq!(
        platform_shortcut_text_for("Ctrl/Command+drag", false),
        "Ctrl+drag"
    );
    assert_eq!(
        platform_shortcut_text_for("Ctrl/⌘+Shift", false),
        "Ctrl+Shift"
    );
    assert_eq!(
        platform_shortcut_text_for("Strg/⌘+Ziehen", false),
        "Strg+Ziehen"
    );
}

#[test]
fn dynamic_arguments_keep_shortcut_words_unchanged() {
    let manager = LocaleManager::for_tests();
    let rendered = manager.text_with(
        crate::i18n::message_id!("about-version"),
        Some(&args(&[("version", "Ctrl/Command Strg 2.0")])),
    );
    assert!(rendered.contains("Ctrl/Command Strg 2.0"), "{rendered}");
    assert!(!rendered.contains('⌘'), "{rendered}");
}

#[test]
fn shortcut_argument_protection_round_trips_masks_and_escape_markers() {
    let original = "Ctrl/Command \u{E000}\u{E001}\u{E002}a Strg";
    let protected = protect_shortcut_words(original);
    assert!(!protected.contains("Ctrl") && !protected.contains("Strg"));
    assert_eq!(restore_shortcut_words(&protected), original);
}

#[test]
fn protected_arguments_keep_their_words_while_templates_are_localized() {
    let argument = "Ctrl/Command+Z Strg";
    let protected = protect_shortcut_words(argument);
    let rendered = platform_shortcut_text_for(&format!("{protected} Ctrl/Command+Z"), true);
    assert_eq!(restore_shortcut_words(&rendered), format!("{argument} ⌘+Z"));
}

#[test]
fn auto_cold_launch_resolves_os_language() {
    let source = Fixed(vec!["de-DE"]);
    let (manager, snapshot) = LocaleManager::startup(None, &source);
    assert_eq!(snapshot.preference, UiLanguagePreference::Auto);
    assert_eq!(snapshot.auto_resolved, "de");
    assert_eq!(snapshot.active_tag, "de");
    assert_eq!(snapshot.render_tag, "de");
    assert_eq!(
        manager.tr(crate::i18n::message_id!("settings-language-label")),
        "Sprache"
    );
}

#[test]
fn unavailable_catalog_renders_english_keeping_tag() {
    // `ja` is known but not embedded (CJK needs a bundled font).
    let source = Fixed(vec!["ja-JP"]);
    let (manager, snapshot) = LocaleManager::startup(None, &source);
    assert_eq!(snapshot.active_tag, "ja");
    assert_eq!(snapshot.render_tag, "en");
    assert_eq!(
        manager.tr(crate::i18n::message_id!("settings-language-label")),
        "Language"
    );
}

#[test]
fn manual_switch_rerenders_and_outlives_os_change() {
    let source = Fixed(vec!["de-DE"]);
    let (mut manager, _) = LocaleManager::startup(None, &source);
    manager.set_preference(UiLanguagePreference::Explicit("ru"));
    assert_eq!(manager.snapshot().active_tag, "ru");
    assert_eq!(
        manager.tr(crate::i18n::message_id!("settings-language-label")),
        "Язык"
    );
    // OS list is snapshotted: later OS changes do not leak in.
    assert_eq!(manager.snapshot().auto_resolved, "de");
}

#[test]
fn using_system_language_refreshes_auto_and_active_catalog() {
    let (mut manager, _) = LocaleManager::startup(None, &Fixed(vec!["ru-RU"]));
    manager.set_preference(UiLanguagePreference::Explicit("de"));

    assert_eq!(manager.system_render_tag(), "ru");

    manager.use_system_language(&Fixed(vec!["ru-RU"]));

    assert_eq!(manager.snapshot().preference, UiLanguagePreference::Auto);
    assert_eq!(manager.snapshot().auto_resolved, "ru");
    assert_eq!(manager.snapshot().active_tag, "ru");
    assert_eq!(manager.snapshot().render_tag, "ru");
}

#[test]
fn using_system_language_keeps_unavailable_tag_but_renders_english() {
    let (mut manager, _) = LocaleManager::startup(None, &Fixed(vec!["de-DE"]));

    manager.use_system_language(&Fixed(vec!["ja-JP"]));

    assert_eq!(manager.snapshot().preference, UiLanguagePreference::Auto);
    assert_eq!(manager.snapshot().auto_resolved, "ja");
    assert_eq!(manager.snapshot().active_tag, "ja");
    assert_eq!(manager.snapshot().render_tag, "en");
}

#[test]
fn preference_survives_restart_through_sidecar() {
    let dir = std::env::temp_dir().join(format!(
        "occluview-i18n-restart-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    preference::save(&dir, &UiLanguagePreference::Explicit("ru")).expect("save");
    let source = Fixed(vec!["de-DE"]);
    let (manager, snapshot) = LocaleManager::startup(Some(&dir), &source);
    assert_eq!(snapshot.active_tag, "ru");
    assert_eq!(
        manager.tr(crate::i18n::message_id!("settings-language-label")),
        "Язык"
    );
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn missing_message_never_blanks_or_leaks_key() {
    let source = Fixed(vec!["ru"]);
    let (manager, _) = LocaleManager::startup(None, &source);
    let rendered = manager.tr(MessageId::new("no-such-key"));
    assert_eq!(rendered, "⟦no-such-key⟧");
}

#[test]
fn variables_flow_to_the_active_catalog() {
    let source = Fixed(vec!["ru"]);
    let (manager, _) = LocaleManager::startup(None, &source);
    let rendered = manager.text_with(
        crate::i18n::message_id!("about-version"),
        Some(&args(&[("version", "2.0")])),
    );
    // Bidi isolation marks around the variable are Fluent default.
    assert_eq!(rendered, "Версия \u{2068}2.0\u{2069}");
}

#[test]
fn window_title_resolves_per_generation() {
    let (manager, _) = LocaleManager::startup(None, &Fixed(vec!["fr-FR"]));
    assert_eq!(manager.window_title(), "OccluView 3D Viewer");
    assert_eq!(manager.snapshot().render_tag, "fr");
}

#[test]
fn every_embedded_catalog_renders_its_own_label() {
    for (tag, expected) in [
        ("en", "Language"),
        ("ru", "Язык"),
        ("de", "Sprache"),
        ("es", "Idioma"),
        ("fr", "Langue"),
        ("it", "Lingua"),
        ("pt-BR", "Idioma"),
    ] {
        let (manager, snapshot) = LocaleManager::startup(None, &Fixed(vec![tag]));
        assert_eq!(snapshot.render_tag, tag);
        assert_eq!(
            manager.tr(crate::i18n::message_id!("settings-language-label")),
            expected
        );
    }
}

#[test]
fn language_options_cover_every_embedded_catalog() {
    for tag in EMBEDDED_TAGS {
        assert!(!endonym(tag).is_empty(), "missing endonym for {tag}");
    }
    assert_eq!(endonym("en"), "English");
    assert_eq!(endonym("pt-BR"), "Português (Brasil)");
    assert_eq!(endonym("xx"), "xx");
}

#[test]
fn known_unembedded_tags_have_native_endonyms() {
    assert_eq!(endonym("zh-Hans"), "简体中文");
    assert_eq!(endonym("ja"), "日本語");
    assert_eq!(endonym("ko"), "한국어");
}

#[test]
fn pseudo_spot_checks_bracket_single_line_keys() {
    let pseudo = catalog::pseudo_catalog().expect("pseudo builds");
    for key in ["app-window-title", "settings-shortcuts", "about-tagline"] {
        let rendered = pseudo.text(key).unwrap_or_else(|| key.to_owned());
        assert!(
            rendered.starts_with('⟦'),
            "pseudo must bracket '{key}', got '{rendered}'"
        );
    }
    let rendered = pseudo
        .format("about-version", Some(&args(&[("version", "1")])))
        .expect("formats");
    assert!(rendered.contains('⟦') && rendered.contains('1'));
}

#[test]
fn layer_tint_palette_names_are_translated_in_all_embedded_locales() {
    let expected = [
        ("en", "Cobalt"),
        ("de", "Kobalt"),
        ("es", "Cobalto"),
        ("fr", "Cobalt"),
        ("it", "Cobalto"),
        ("pt-BR", "Cobalto"),
        ("ru", "Кобальт"),
    ];
    for (tag, value) in expected {
        let mut locale = LocaleManager::for_tests();
        locale.set_preference(UiLanguagePreference::Explicit(tag));
        assert_eq!(
            locale.tr(crate::i18n::message_id!("tint-color-cobalt")),
            value,
            "locale {tag}"
        );
    }
}
