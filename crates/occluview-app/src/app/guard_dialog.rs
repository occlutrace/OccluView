//! Shared unsaved-work guard modal; callers supply the text and dispatch the action.

use eframe::egui;

use crate::ui::icons::AppIcon;
use crate::ui::modal_surface::{DialogSpec, show_dialog};
use crate::ui::theme;

/// Guard dialog width in points.
const GUARD_DIALOG_WIDTH: f32 = 420.0;
/// Guard dialog height in points.
const GUARD_DIALOG_HEIGHT: f32 = 150.0;
pub(super) struct GuardDialogSpec<'a> {
    pub(super) id: &'static str,
    pub(super) title: &'a str,
    pub(super) headline: &'a str,
    pub(super) note: Option<&'a str>,
    pub(super) detail: &'a str,
    pub(super) destructive_label: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GuardDialogAction {
    Save,
    Destructive,
    Cancel,
}

pub(super) struct GuardDialogResponse {
    pub(super) action: Option<GuardDialogAction>,
}

/// Draw the shared unsaved-work guard; closing without choosing returns `Cancel`.
pub(super) fn show_guard_dialog(
    ctx: &egui::Context,
    locale: &crate::i18n::LocaleManager,
    spec: GuardDialogSpec<'_>,
) -> GuardDialogResponse {
    let mut action = None;
    let cancel = locale.tr(crate::i18n::message_id!("guard-cancel"));
    let save = locale.tr(crate::i18n::message_id!("guard-save"));
    let modal = show_dialog(
        ctx,
        egui::Id::new(spec.id),
        egui::vec2(GUARD_DIALOG_WIDTH, GUARD_DIALOG_HEIGHT),
        DialogSpec {
            title: spec.title,
            icon: Some(AppIcon::Warn),
            close_label: &cancel,
        },
        |ui| {
            ui.label(
                egui::RichText::new(spec.headline)
                    .strong()
                    .size(theme::metrics::WINDOW_TEXT_PX)
                    .color(theme::ThemeTokens::from_context(ctx).text()),
            );
            if let Some(note) = spec.note {
                ui.label(
                    egui::RichText::new(note)
                        .size(theme::metrics::WINDOW_SECONDARY_PX)
                        .color(theme::ThemeTokens::from_context(ctx).text()),
                );
            }
            ui.label(
                egui::RichText::new(spec.detail)
                    .color(theme::ThemeTokens::from_context(ctx).text_weak())
                    .size(theme::metrics::WINDOW_SECONDARY_PX),
            );
            let available = ui.available_width().max(1.0);
            ui.allocate_ui_with_layout(
                egui::vec2(available, theme::metrics::WINDOW_CONTROL_HEIGHT_PX),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    if theme::quiet_button(ui, spec.destructive_label, true).clicked() {
                        action = Some(GuardDialogAction::Destructive);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::primary_action_button(ui, &save, true).clicked() {
                            action = Some(GuardDialogAction::Save);
                        }
                        if theme::quiet_button(ui, &cancel, true).clicked() {
                            action = Some(GuardDialogAction::Cancel);
                        }
                    });
                },
            );
        },
    );
    if crate::ui::modal_surface::explicit_dismiss(&modal, ctx) && action.is_none() {
        action = Some(GuardDialogAction::Cancel);
    }
    GuardDialogResponse { action }
}

#[cfg(test)]
mod tests;
