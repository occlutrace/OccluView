use super::SettingsAction;
use crate::desktop::update_notice::UpdateCheckStatus;
use crate::i18n::LocaleManager;
use crate::ui::ui_theme;
use eframe::egui;

pub(super) fn update_row(
    ui: &mut egui::Ui,
    status: &UpdateCheckStatus,
    locale: &LocaleManager,
    action: &mut Option<SettingsAction>,
) {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), super::ROW_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let enabled = !matches!(
                status,
                UpdateCheckStatus::Disabled | UpdateCheckStatus::Checking
            );
            if ui
                .add_enabled(
                    enabled,
                    egui::Button::new(locale.tr(crate::i18n::message_id!("settings-check-now"))),
                )
                .on_disabled_hover_text(match status {
                    UpdateCheckStatus::Disabled => {
                        locale.tr(crate::i18n::message_id!("settings-check-disabled-hint"))
                    }
                    _ => locale.tr(crate::i18n::message_id!("settings-check-busy-hint")),
                })
                .clicked()
            {
                *action = Some(SettingsAction::CheckForUpdates);
            }
            ui.add_space(5.0);
            let (text, color, detail) =
                update_status_text(status, locale, ui_theme::ThemeTokens::from_ui(ui));
            if !text.is_empty() {
                let response = ui.label(egui::RichText::new(text).size(10.5).color(color));
                if let Some(detail) = detail {
                    response.on_hover_text(detail);
                }
            }
        },
    );
}

fn update_status_text<'a>(
    status: &'a UpdateCheckStatus,
    locale: &LocaleManager,
    theme: ui_theme::ThemeTokens,
) -> (String, egui::Color32, Option<&'a str>) {
    match status {
        UpdateCheckStatus::Idle => (String::new(), theme.text_weak(), None),
        UpdateCheckStatus::Disabled => (
            locale.tr(crate::i18n::message_id!("settings-update-disabled")),
            theme.text_muted(),
            None,
        ),
        UpdateCheckStatus::Checking => (
            locale.tr(crate::i18n::message_id!("settings-update-checking")),
            theme.text_weak(),
            None,
        ),
        UpdateCheckStatus::Current => (
            locale.tr(crate::i18n::message_id!("settings-update-current")),
            theme.text_weak(),
            None,
        ),
        UpdateCheckStatus::Available(version) => (
            locale.tr(crate::i18n::message_id!("update-available-title")),
            theme.text(),
            Some(version.as_str()),
        ),
        UpdateCheckStatus::Skipped(version) => (
            locale.tr(crate::i18n::message_id!("settings-update-skipped")),
            theme.text_muted(),
            Some(version.as_str()),
        ),
        UpdateCheckStatus::Failed(error) => (
            locale.tr(crate::i18n::message_id!("settings-update-failed")),
            theme.danger(),
            Some(error.as_str()),
        ),
    }
}
