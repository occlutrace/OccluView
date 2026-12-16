//! Shared unsaved-work guard modal; callers supply the text and dispatch the action.

use eframe::egui;

use crate::ui::icons::AppIcon;
use crate::ui::theme;

/// Guard dialog width in points.
const GUARD_DIALOG_WIDTH: f32 = 420.0;
/// Guard dialog height in points.
const GUARD_DIALOG_HEIGHT: f32 = 150.0;
/// Horizontal item spacing inside the guard dialog in points.
const GUARD_DIALOG_ITEM_SPACING_X: f32 = 6.0;
/// Vertical item spacing inside the guard dialog in points.
const GUARD_DIALOG_ITEM_SPACING_Y: f32 = 4.0;
/// Guard dialog icon size in points.
const GUARD_DIALOG_ICON_SIZE: f32 = 16.0;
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
                egui::vec2(GUARD_DIALOG_ITEM_SPACING_X, GUARD_DIALOG_ITEM_SPACING_Y);
            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(
                    egui::vec2(GUARD_DIALOG_ICON_SIZE, GUARD_DIALOG_ICON_SIZE),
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
mod tests {
    use eframe::egui;

    use super::{GuardDialogSpec, show_guard_dialog};

    /// Width of the test screen in points.
    const TEST_SCREEN_WIDTH: f32 = 800.0;
    /// Height of the test screen in points.
    const TEST_SCREEN_HEIGHT: f32 = 600.0;
    /// Maximum allowed guard dialog width in points.
    const MAX_GUARD_WIDTH: f32 = 460.0;
    /// Maximum allowed guard dialog height in points.
    const MAX_GUARD_HEIGHT: f32 = 150.0;

    #[test]
    fn production_guard_dialog_stays_content_sized() -> anyhow::Result<()> {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(TEST_SCREEN_WIDTH, TEST_SCREEN_HEIGHT),
            )),
            ..Default::default()
        };
        ctx.run_ui(input, |ui| {
            let locale = crate::i18n::LocaleManager::for_tests();
            let _ = show_guard_dialog(
                ui.ctx(),
                &locale,
                GuardDialogSpec {
                    id: "guard-size-contract",
                    title: "Unsaved mesh edits",
                    headline: "Edited layers have not been saved to disk.",
                    note: Some("3 edited layers are affected."),
                    detail: "Save exports each edited layer and then closes.",
                    destructive_label: "Close without saving",
                },
            );
        })
        .drop_without_applying_deltas();

        let Some(rect) =
            ctx.memory(|memory| memory.area_rect(egui::Id::new("guard-size-contract")))
        else {
            return Err(anyhow::anyhow!("the production guard should render"));
        };
        assert!(
            rect.width() <= MAX_GUARD_WIDTH,
            "guard width was {}",
            rect.width()
        );
        assert!(
            rect.height() <= MAX_GUARD_HEIGHT,
            "guard height was {}",
            rect.height()
        );
        Ok(())
    }
}
