//! Passive viewport overlays: empty-state call to action, status line, and the
//! file-hover drop cursor.

use eframe::egui;

use super::SceneContext;
use crate::ui::app_chrome::status_overlay_rect;
use crate::ui::interaction_hints::{ContextualHint, render_contextual_hint};
use crate::ui::theme;

/// Width of the empty-state card in points.
const EMPTY_STATE_CARD_WIDTH: f32 = 340.0;
/// Height of the empty-state card in points.
const EMPTY_STATE_CARD_HEIGHT: f32 = 120.0;
/// Size of the empty-state icon in points.
const EMPTY_STATE_ICON_SIZE: f32 = 34.0;
/// Spacing below the empty-state icon in points.
const EMPTY_STATE_ICON_SPACING: f32 = 4.0;
/// Font size of the empty-state title in points.
const EMPTY_STATE_TITLE_FONT_SIZE: f32 = 14.0;
/// Font size of the empty-state body text in points.
const EMPTY_STATE_BODY_FONT_SIZE: f32 = 11.5;
/// Font size of the empty-state shortcut hint in points.
const EMPTY_STATE_HINT_FONT_SIZE: f32 = 10.5;
/// Size of the loading status spinner in points.
const STATUS_SPINNER_SIZE: f32 = 13.0;
/// Font size of the status line text in points.
const STATUS_TEXT_FONT_SIZE: f32 = 11.5;

/// Show the copy cursor while files hover, without painting a frame.
pub(super) fn set_drop_hover_cursor(ctx: &egui::Context) {
    let hovering = ctx.input(|input| !input.raw.hovered_files.is_empty());
    if !hovering {
        return;
    }
    ctx.set_cursor_icon(egui::CursorIcon::Copy);
}

impl SceneContext<'_> {
    /// Centered call to action; clicking opens the Open dialog.
    pub(super) fn show_empty_state(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        ctx: &egui::Context,
    ) {
        if response.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if self.input_allowed && !self.ui.modal_dialog_open() && response.clicked() {
            self.scene_ui.open_dialog_requested = true;
            ctx.request_repaint();
        }
        let card_rect = egui::Rect::from_center_size(
            response.rect.center(),
            egui::vec2(EMPTY_STATE_CARD_WIDTH, EMPTY_STATE_CARD_HEIGHT),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(card_rect), |ui| {
            ui.vertical_centered(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(
                    egui::vec2(EMPTY_STATE_ICON_SIZE, EMPTY_STATE_ICON_SIZE),
                    egui::Sense::hover(),
                );
                crate::ui::icons::paint(
                    ui.painter(),
                    icon_rect,
                    crate::ui::icons::AppIcon::Open,
                    theme::ThemeTokens::from_ui(ui).text_weak(),
                );
                ui.add_space(EMPTY_STATE_ICON_SPACING);
                ui.label(
                    egui::RichText::new(
                        self.ui
                            .locale
                            .tr(crate::i18n::message_id!("empty-open-file")),
                    )
                    .color(theme::ThemeTokens::from_ui(ui).text())
                    .size(EMPTY_STATE_TITLE_FONT_SIZE)
                    .strong(),
                );
                ui.label(
                    egui::RichText::new(
                        self.ui
                            .locale
                            .tr(crate::i18n::message_id!("empty-formats-hint")),
                    )
                    .color(theme::ThemeTokens::from_ui(ui).text_weak())
                    .size(EMPTY_STATE_BODY_FONT_SIZE),
                );
                ui.label(
                    egui::RichText::new(
                        self.ui
                            .locale
                            .tr(crate::i18n::message_id!("help-gesture-open")),
                    )
                    .color(theme::ThemeTokens::from_ui(ui).text_muted())
                    .size(EMPTY_STATE_HINT_FONT_SIZE),
                );
            });
        });
    }

    pub(super) fn show_status_overlay(&self, ui: &mut egui::Ui, viewport_rect: egui::Rect) {
        let pointer_over_viewport = ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|pointer| viewport_rect.contains(pointer));
        if self.scene_ui.status_message.is_none()
            && !self.loader.has_work_for(self.scene_key)
            && !pointer_over_viewport
        {
            return;
        }
        let rect = status_overlay_rect(viewport_rect);
        let ink = theme::viewport_ink(self.persistence.settings.viewport_background.is_dark());
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.set_width(rect.width());
            ui.horizontal(|ui| {
                if self.loader.has_work_for(self.scene_key) {
                    ui.add(egui::Spinner::new().size(STATUS_SPINNER_SIZE));
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(
                                self.ui.locale.tr(crate::i18n::message_id!("loading-scene")),
                            )
                            .color(ink)
                            .size(STATUS_TEXT_FONT_SIZE),
                        )
                        .truncate(),
                    );
                }
                if let Some(message) = &self.scene_ui.status_message {
                    let response = ui.add(
                        egui::Label::new(
                            egui::RichText::new(message)
                                .color(ink)
                                .size(STATUS_TEXT_FONT_SIZE),
                        )
                        .truncate(),
                    );
                    response.on_hover_text(message);
                } else if pointer_over_viewport {
                    render_contextual_hint(
                        ui,
                        ContextualHint {
                            context: self.interaction_hint_context(),
                            scroll_behavior: self.persistence.settings.scroll_behavior,
                        },
                        ink,
                        &self.ui.locale,
                    );
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_hover_keeps_drop_cursor_without_painting_a_viewport_frame() {
        let ctx = egui::Context::default();
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                hovered_files: vec![egui::HoveredFile::default()],
                ..Default::default()
            },
            |ui| {
                let ctx = ui.ctx().clone();
                set_drop_hover_cursor(&ctx);
            },
        );

        let cursor_icon = output.platform_output.cursor_icon;
        let paints_viewport_frame = output
            .shapes
            .iter()
            .any(|clipped| matches!(clipped.shape, egui::epaint::Shape::Rect(_)));
        output.drop_without_applying_deltas();

        assert_eq!(
            cursor_icon,
            egui::CursorIcon::Copy,
            "file hover must still advertise an open/drop action"
        );
        assert!(
            !paints_viewport_frame,
            "file hover must not paint a border around the whole viewport"
        );
    }
}
