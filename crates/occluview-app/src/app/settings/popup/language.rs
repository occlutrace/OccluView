//! Inline language selector that emits explicit-language or system-language settings actions.

use eframe::egui;

use super::{SettingsAction, keep_focused_visible};
use crate::i18n::catalog::EMBEDDED_TAGS;
use crate::i18n::message_id;
use crate::i18n::preference::UiLanguagePreference;
use crate::i18n::{LocaleManager, endonym};
use crate::ui::theme::{self, metrics};

const LANGUAGE_SELECTOR_ID: &str = "settings-language-selector-v2";
// Radio sentinel for the System row; not a catalog tag.
const SYSTEM_LANGUAGE_OPTION: &str = "__system_language__";

pub(super) fn language_header(locale: &LocaleManager) -> String {
    format!(
        "{} · {}",
        locale.tr(message_id!("settings-language-label")),
        selected_language_summary(locale)
    )
}

/// Inline selector. It must not open another popup.
pub(super) fn language_section(
    ui: &mut egui::Ui,
    locale: &LocaleManager,
    action: &mut Option<SettingsAction>,
) {
    let header = language_header(locale);
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = super::ROW_HEIGHT;
        ui.visuals_mut().collapsing_header_frame = true;
        let response = egui::CollapsingHeader::new(header)
            .id_salt(LANGUAGE_SELECTOR_ID)
            .icon(theme::paint_disclosure_icon)
            .show(ui, |ui| {
                let mut selected = match locale.snapshot().preference {
                    UiLanguagePreference::Auto => SYSTEM_LANGUAGE_OPTION,
                    UiLanguagePreference::Explicit(tag) => tag,
                };
                let system = ui.radio_value(
                    &mut selected,
                    SYSTEM_LANGUAGE_OPTION,
                    system_language_choice_label(locale),
                );
                keep_focused_visible(ui, &system);
                if system.clicked() {
                    *action = Some(SettingsAction::UseSystemLanguage);
                    ui.close();
                    ui.ctx().request_repaint();
                }
                for tag in EMBEDDED_TAGS {
                    let option = ui.radio_value(&mut selected, tag, endonym(tag));
                    keep_focused_visible(ui, &option);
                    if option.clicked() {
                        *action = Some(SettingsAction::SetExplicitLanguage(tag));
                        ui.close();
                        ui.ctx().request_repaint();
                    }
                }
                if let Some(tag) = active_language_fallback_tag(locale) {
                    ui.add_space(metrics::SPACE_2XS);
                    ui.label(
                        egui::RichText::new(locale.tr_with(
                            message_id!("settings-language-catalog-fallback"),
                            &[("tag", tag)],
                        ))
                        .size(metrics::WINDOW_SECONDARY_PX)
                        .color(theme::ThemeTokens::from_ui(ui).text_weak()),
                    );
                }
            });
        keep_focused_visible(ui, &response.header_response);
    });
}

fn selected_language_summary(locale: &LocaleManager) -> String {
    match &locale.snapshot().preference {
        UiLanguagePreference::Auto => locale.tr(message_id!("settings-language-auto")),
        UiLanguagePreference::Explicit(_) => endonym(locale.snapshot().render_tag).to_owned(),
    }
}

fn system_language_choice_label(locale: &LocaleManager) -> String {
    locale.tr_with(
        message_id!("settings-language-auto-current"),
        &[("language", endonym(locale.system_render_tag()))],
    )
}

fn active_language_fallback_tag(locale: &LocaleManager) -> Option<&'static str> {
    let snapshot = locale.snapshot();
    (snapshot.active_tag != snapshot.render_tag).then_some(snapshot.active_tag)
}
