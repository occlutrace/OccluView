use super::SettingsAction;
use crate::i18n::catalog::EMBEDDED_TAGS;
use crate::i18n::preference::UiLanguagePreference;
use crate::i18n::{endonym, LocaleManager};
use crate::ui::ui_theme;
use eframe::egui;

const LANGUAGE_SELECTOR_ID: &str = "settings-language-selector-v2";
// Radio sentinel for the System row; never a catalog tag.
const SYSTEM_LANGUAGE_OPTION: &str = "__system_language__";

/// Heading of the language selector: the label and the rendered language.
pub(super) fn language_header(locale: &LocaleManager) -> String {
    format!(
        "{} · {}",
        locale.text(crate::i18n::message_id!("settings-language-label")),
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
        egui::CollapsingHeader::new(header)
            .id_salt(LANGUAGE_SELECTOR_ID)
            .show(ui, |ui| {
                let mut selected = match locale.snapshot().preference {
                    UiLanguagePreference::Auto => SYSTEM_LANGUAGE_OPTION,
                    UiLanguagePreference::Explicit(tag) => tag,
                };
                if ui
                    .radio_value(
                        &mut selected,
                        SYSTEM_LANGUAGE_OPTION,
                        system_language_choice_label(locale),
                    )
                    .clicked()
                {
                    *action = Some(SettingsAction::UseSystemLanguage);
                    ui.close();
                    ui.ctx().request_repaint();
                }
                for tag in EMBEDDED_TAGS {
                    if ui.radio_value(&mut selected, tag, endonym(tag)).clicked() {
                        *action = Some(SettingsAction::SetExplicitLanguage(tag));
                        ui.close();
                        ui.ctx().request_repaint();
                    }
                }
                if let Some(tag) = active_language_fallback_tag(locale) {
                    ui.add_space(2.0);
                    ui.label(
                        egui::RichText::new(locale.tr_with(
                            crate::i18n::message_id!("settings-language-catalog-fallback"),
                            &[("tag", tag)],
                        ))
                        .size(10.5)
                        .color(ui_theme::ThemeTokens::from_ui(ui).text_muted()),
                    );
                }
            });
    });
}

pub(super) fn selected_language_summary(locale: &LocaleManager) -> String {
    match &locale.snapshot().preference {
        UiLanguagePreference::Auto => {
            locale.text(crate::i18n::message_id!("settings-language-auto"))
        }
        UiLanguagePreference::Explicit(tag) if *tag == locale.snapshot().render_tag => {
            endonym(tag).to_owned()
        }
        UiLanguagePreference::Explicit(_) => endonym(locale.snapshot().render_tag).to_owned(),
    }
}

fn system_language_choice_label(locale: &LocaleManager) -> String {
    locale.tr_with(
        crate::i18n::message_id!("settings-language-auto-current"),
        &[("language", endonym(locale.system_render_tag()))],
    )
}

fn active_language_fallback_tag(locale: &LocaleManager) -> Option<&'static str> {
    let snapshot = locale.snapshot();
    (snapshot.active_tag != snapshot.render_tag).then_some(snapshot.active_tag)
}
