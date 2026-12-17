//! Shared unsaved-work guard modal; callers supply the text and dispatch the action.

use eframe::egui;

use crate::ui::icons::AppIcon;
use crate::ui::theme;

/// Guard dialog width in points.
const GUARD_DIALOG_WIDTH: f32 = 420.0;
/// Guard dialog height in points.
const GUARD_DIALOG_HEIGHT: f32 = 150.0;
/// Guard dialog title font size in points.
const GUARD_DIALOG_TITLE_FONT_SIZE: f32 = 13.0;
/// Guard dialog headline font size in points.
const GUARD_DIALOG_HEADLINE_FONT_SIZE: f32 = 12.5;
/// Guard dialog note font size in points.
const GUARD_DIALOG_NOTE_FONT_SIZE: f32 = 11.5;
/// Guard dialog detail font size in points.
const GUARD_DIALOG_DETAIL_FONT_SIZE: f32 = 11.0;
/// Height of the guard dialog action row in points.
const GUARD_DIALOG_ACTIONS_HEIGHT: f32 = 28.0;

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
    let modal = crate::ui::modal_surface::show_compact_information_modal(
        ctx,
        egui::Id::new(spec.id),
        egui::vec2(GUARD_DIALOG_WIDTH, GUARD_DIALOG_HEIGHT),
        &cancel,
        |ui| {
            ui.spacing_mut().item_spacing =
                egui::vec2(theme::metrics::SPACE_S, theme::metrics::SPACE_XS);
            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(
                    egui::vec2(
                        theme::metrics::ICON_STANDARD_PX,
                        theme::metrics::ICON_STANDARD_PX,
                    ),
                    egui::Sense::hover(),
                );
                crate::ui::icons::paint(
                    ui.painter(),
                    icon_rect,
                    AppIcon::Warn,
                    theme::ThemeTokens::from_context(ctx).warning(),
                );
                ui.label(
                    egui::RichText::new(spec.title)
                        .strong()
                        .size(GUARD_DIALOG_TITLE_FONT_SIZE)
                        .color(theme::ThemeTokens::from_context(ctx).text()),
                );
            });
            ui.label(
                egui::RichText::new(spec.headline)
                    .strong()
                    .size(GUARD_DIALOG_HEADLINE_FONT_SIZE)
                    .color(theme::ThemeTokens::from_context(ctx).text()),
            );
            if let Some(note) = spec.note {
                ui.label(
                    egui::RichText::new(note)
                        .size(GUARD_DIALOG_NOTE_FONT_SIZE)
                        .color(theme::ThemeTokens::from_context(ctx).text()),
                );
            }
            ui.label(
                egui::RichText::new(spec.detail)
                    .color(theme::ThemeTokens::from_context(ctx).text_weak())
                    .size(GUARD_DIALOG_DETAIL_FONT_SIZE),
            );
            ui.add_space(2.0);
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), GUARD_DIALOG_ACTIONS_HEIGHT),
                egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(true),
                |ui| {
                    if ui
                        .add(theme::primary_button(
                            theme::ThemeTokens::from_context(ctx),
                            &locale.tr(crate::i18n::message_id!("guard-save")),
                        ))
                        .clicked()
                    {
                        action = Some(GuardDialogAction::Save);
                    }
                    if ui.button(spec.destructive_label).clicked() {
                        action = Some(GuardDialogAction::Destructive);
                    }
                    if ui.button(&cancel).clicked() {
                        action = Some(GuardDialogAction::Cancel);
                    }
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
