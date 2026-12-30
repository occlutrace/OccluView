//! Settings row showing update-check status and emitting a check-for-updates action.

use eframe::egui;

use super::{ROW_HEIGHT, SettingsAction};
use crate::desktop::update_notice::{UpdateCheckStatus, update_failure_text};
use crate::i18n::LocaleManager;
use crate::i18n::message_id;
use crate::ui::theme::{self, metrics};

pub(super) fn update_row(
    ui: &mut egui::Ui,
    status: &UpdateCheckStatus,
    locale: &LocaleManager,
    action: &mut Option<SettingsAction>,
) {
    let enabled = !matches!(
        status,
        UpdateCheckStatus::Disabled | UpdateCheckStatus::Checking
    );
    let available = ui.available_width().max(1.0);
    let mut clicked = false;
    ui.allocate_ui_with_layout(
        egui::vec2(available, ROW_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let (text, color, detail) =
                update_status_text(status, locale, theme::ThemeTokens::from_ui(ui));
            if !text.is_empty() {
                let response = ui.add(
                    egui::Label::new(
                        egui::RichText::new(text)
                            .size(metrics::WINDOW_SECONDARY_PX)
                            .color(color),
                    )
                    .wrap(),
                );
                if let Some(detail) = detail {
                    response.on_hover_text(detail);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = locale.tr(message_id!("settings-check-now"));
                let width = theme::button_width(ui, None, &label)
                    + theme::metrics::FITTED_PAD_X_PX;
                let button = theme::window_button_sized(
                    ui,
                    width,
                    None,
                    &label,
                    theme::ButtonKind::Quiet,
                    enabled,
                );
                let button = if enabled {
                    button
                } else {
                    button.on_disabled_hover_text(match status {
                        UpdateCheckStatus::Disabled => {
                            locale.tr(message_id!("settings-check-disabled-hint"))
                        }
                        _ => locale.tr(message_id!("settings-check-busy-hint")),
                    })
                };
                clicked = button.clicked();
            });
        },
    );
    if clicked {
        *action = Some(SettingsAction::CheckForUpdates);
    }
}

fn update_status_text(
    status: &UpdateCheckStatus,
    locale: &LocaleManager,
    theme: theme::ThemeTokens,
) -> (String, egui::Color32, Option<String>) {
    match status {
        UpdateCheckStatus::Idle => (String::new(), theme.text_weak(), None),
        UpdateCheckStatus::Disabled => (
            locale.tr(message_id!("settings-update-disabled")),
            theme.text_muted(),
            None,
        ),
        UpdateCheckStatus::Checking => (
            locale.tr(message_id!("settings-update-checking")),
            theme.text_weak(),
            None,
        ),
        UpdateCheckStatus::Current => (
            locale.tr(message_id!("settings-update-current")),
            theme.text_weak(),
            None,
        ),
        UpdateCheckStatus::Available(version) => (
            locale.tr(message_id!("update-available-title")),
            theme.text(),
            Some(version.clone()),
        ),
        UpdateCheckStatus::Skipped(version) => (
            locale.tr(message_id!("settings-update-skipped")),
            theme.text_muted(),
            Some(version.clone()),
        ),
        UpdateCheckStatus::Failed(error) => (
            locale.tr(message_id!("settings-update-failed")),
            theme.danger(),
            Some(update_failure_text(error, locale)),
        ),
    }
}
