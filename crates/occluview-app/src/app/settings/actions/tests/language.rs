//! Language setting tests: system locale preference and language change actions.

use super::*;
use crate::i18n::LocaleManager;
use crate::i18n::message_id;
use crate::i18n::os::OsLocaleSource;

struct FixedLocales(&'static [&'static str]);

impl OsLocaleSource for FixedLocales {
    fn preferred_languages(&self) -> Vec<String> {
        self.0.iter().map(|tag| (*tag).to_owned()).collect()
    }
}

fn locale_from_system_languages(tags: &'static [&'static str]) -> LocaleManager {
    LocaleManager::startup(None, &FixedLocales(tags)).0
}

#[test]
fn language_selector_opens_inside_settings_and_keeps_parent_open() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let initial = run_tall_toolbar_frame(&ctx, Vec::new())?;
    let _ = click_tall_screen(&ctx, initial.settings_trigger.center())?;
    let visible = run_tall_toolbar_frame(&ctx, Vec::new())?;
    let selector = text_center_containing(&visible.output, &["Language", "System language"])?;

    let _opened = click_tall_screen(&ctx, selector)?;
    assert!(egui::Popup::is_id_open(&ctx, settings_popup_id()));
    let expanded = run_tall_toolbar_frame(&ctx, Vec::new())?;
    let german = text_center(&expanded.output, "Deutsch")?;
    let selected = click_tall_screen(&ctx, german)?;

    assert_eq!(
        selected.settings_action,
        Some(SettingsAction::SetExplicitLanguage("de"))
    );
    assert!(egui::Popup::is_id_open(&ctx, settings_popup_id()));
    let collapsed = run_tall_toolbar_frame(&ctx, Vec::new())?;
    assert!(text_center(&collapsed.output, "Deutsch").is_err());
    Ok(())
}

#[test]
fn system_language_item_reapplies_even_when_already_selected() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let initial = run_tall_toolbar_frame(&ctx, Vec::new())?;
    let _ = click_tall_screen(&ctx, initial.settings_trigger.center())?;
    let visible = run_tall_toolbar_frame(&ctx, Vec::new())?;
    let selector = text_center_containing(&visible.output, &["Language", "System language"])?;

    let _ = click_tall_screen(&ctx, selector)?;
    let expanded = run_tall_toolbar_frame(&ctx, Vec::new())?;
    let system = text_center_containing(&expanded.output, &["System language", "English"])?;
    let selected = click_tall_screen(&ctx, system)?;

    assert_eq!(
        selected.settings_action,
        Some(SettingsAction::UseSystemLanguage)
    );
    assert!(egui::Popup::is_id_open(&ctx, settings_popup_id()));
    Ok(())
}

#[test]
fn language_selector_keeps_its_open_state_across_a_catalog_switch() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let english = LocaleManager::for_tests();
    let mut russian = LocaleManager::for_tests();
    russian.set_preference(UiLanguagePreference::Explicit("ru"));

    let initial = run_tall_toolbar_frame_with_locale(&ctx, Vec::new(), &english)?;
    let _ = click_tall_screen_with_locale(&ctx, &english, initial.settings_trigger.center())?;
    let visible = run_tall_toolbar_frame_with_locale(&ctx, Vec::new(), &english)?;
    let selector = text_center_containing(&visible.output, &["Language", "System language"])?;
    let _ = click_tall_screen_with_locale(&ctx, &english, selector)?;

    let localized = run_tall_toolbar_frame_with_locale(&ctx, Vec::new(), &russian)?;
    assert!(egui::Popup::is_id_open(&ctx, settings_popup_id()));
    assert!(text_center(&localized.output, "Deutsch").is_ok());
    Ok(())
}

#[test]
fn system_language_fallback_is_visible_for_an_unavailable_system_catalog() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let manager = locale_from_system_languages(&["ja-JP"]);
    let expected_notice = manager.tr_with(
        message_id!("settings-language-catalog-fallback"),
        &[("tag", "ja")],
    );

    let initial = run_tall_toolbar_frame_with_locale(&ctx, Vec::new(), &manager)?;
    let _ = click_tall_screen_with_locale(&ctx, &manager, initial.settings_trigger.center())?;
    let visible = run_tall_toolbar_frame_with_locale(&ctx, Vec::new(), &manager)?;
    let selector = text_center_containing(&visible.output, &["Language", "System language"])?;
    let _ = click_tall_screen_with_locale(&ctx, &manager, selector)?;
    let expanded = run_tall_toolbar_frame_with_locale(&ctx, Vec::new(), &manager)?;

    assert!(text_center(&expanded.output, &expected_notice).is_ok());
    Ok(())
}

#[test]
fn explicit_language_hides_an_unrelated_system_fallback() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let mut manager = locale_from_system_languages(&["ja-JP"]);
    manager.set_preference(UiLanguagePreference::Explicit("de"));
    let unrelated_notice = manager.tr_with(
        message_id!("settings-language-catalog-fallback"),
        &[("tag", "ja")],
    );

    let initial = run_tall_toolbar_frame_with_locale(&ctx, Vec::new(), &manager)?;
    let _ = click_tall_screen_with_locale(&ctx, &manager, initial.settings_trigger.center())?;
    let visible = run_tall_toolbar_frame_with_locale(&ctx, Vec::new(), &manager)?;
    let selector = text_center_containing(&visible.output, &["Sprache", "Deutsch"])?;
    let _ = click_tall_screen_with_locale(&ctx, &manager, selector)?;
    let expanded = run_tall_toolbar_frame_with_locale(&ctx, Vec::new(), &manager)?;

    assert!(text_center(&expanded.output, &unrelated_notice).is_err());
    Ok(())
}

#[test]
fn explicit_language_fallback_is_visible_for_an_unavailable_catalog() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let mut manager = locale_from_system_languages(&["de-DE"]);
    manager.set_preference(UiLanguagePreference::Explicit("ja"));
    let expected_notice = manager.tr_with(
        message_id!("settings-language-catalog-fallback"),
        &[("tag", "ja")],
    );

    let initial = run_tall_toolbar_frame_with_locale(&ctx, Vec::new(), &manager)?;
    let _ = click_tall_screen_with_locale(&ctx, &manager, initial.settings_trigger.center())?;
    let visible = run_tall_toolbar_frame_with_locale(&ctx, Vec::new(), &manager)?;
    let selector = text_center_containing(&visible.output, &["Language", "English"])?;
    let _ = click_tall_screen_with_locale(&ctx, &manager, selector)?;
    let expanded = run_tall_toolbar_frame_with_locale(&ctx, Vec::new(), &manager)?;

    assert!(text_center(&expanded.output, &expected_notice).is_ok());
    Ok(())
}
