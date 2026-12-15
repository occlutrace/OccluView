//! Shared unsaved-work guard modal; callers supply the text and dispatch the action.

use eframe::egui;

use crate::ui::icons::AppIcon;
use crate::ui::theme;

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
        egui::vec2(420.0, 150.0),
        &cancel,
        |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
            ui.horizontal(|ui| {
                let (icon_rect, _) =
                    ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                crate::ui::icons::paint(
                    ui.painter(),
                    icon_rect,
                    AppIcon::Warn,
                    theme::ThemeTokens::from_context(ctx).warning(),
                );
                ui.label(
                    egui::RichText::new(spec.title)
                        .strong()
                        .size(13.0)
                        .color(theme::ThemeTokens::from_context(ctx).text()),
                );
            });
            ui.label(
                egui::RichText::new(spec.headline)
                    .strong()
                    .size(12.5)
                    .color(theme::ThemeTokens::from_context(ctx).text()),
            );
            if let Some(note) = spec.note {
                ui.label(
                    egui::RichText::new(note)
                        .size(11.5)
                        .color(theme::ThemeTokens::from_context(ctx).text()),
                );
            }
            ui.label(
                egui::RichText::new(spec.detail)
                    .color(theme::ThemeTokens::from_context(ctx).text_weak())
                    .size(11.0),
            );
            ui.add_space(2.0);
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), 28.0),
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

    use super::{show_guard_dialog, GuardDialogSpec};

    #[test]
    fn production_guard_dialog_stays_content_sized() -> anyhow::Result<()> {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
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
        assert!(rect.width() <= 460.0, "guard width was {}", rect.width());
        assert!(rect.height() <= 150.0, "guard height was {}", rect.height());
        Ok(())
    }
}
