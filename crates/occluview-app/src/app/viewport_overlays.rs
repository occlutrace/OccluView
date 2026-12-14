//! Empty-viewport call to action, and the drop cursor shown while files hover.

use eframe::egui;

use super::SceneContext;

impl SceneContext<'_> {
    /// Show the copy cursor while files hover, without painting a frame.
    pub(super) fn set_drop_hover_cursor_if_hovering(ctx: &egui::Context) {
        let hovering = ctx.input(|input| !input.raw.hovered_files.is_empty());
        if !hovering {
            return;
        }
        ctx.set_cursor_icon(egui::CursorIcon::Copy);
    }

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
        let card_rect =
            egui::Rect::from_center_size(response.rect.center(), egui::vec2(340.0, 120.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(card_rect), |ui| {
            ui.vertical_centered(|ui| {
                let (icon_rect, _) =
                    ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
                crate::ui::icons::paint(
                    ui.painter(),
                    icon_rect,
                    crate::ui::icons::AppIcon::Open,
                    crate::ui::ui_theme::ThemeTokens::from_ui(ui).text_weak(),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        self.ui
                            .locale
                            .text(crate::i18n::message_id!("empty-open-file")),
                    )
                    .color(crate::ui::ui_theme::ThemeTokens::from_ui(ui).text())
                    .size(14.0)
                    .strong(),
                );
                ui.label(
                    egui::RichText::new(
                        self.ui
                            .locale
                            .text(crate::i18n::message_id!("empty-formats-hint")),
                    )
                    .color(crate::ui::ui_theme::ThemeTokens::from_ui(ui).text_weak())
                    .size(11.5),
                );
                ui.label(
                    egui::RichText::new(crate::i18n::platform_shortcut_text("Ctrl+O"))
                        .color(crate::ui::ui_theme::ThemeTokens::from_ui(ui).text_muted())
                        .size(10.5),
                );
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
                SceneContext::set_drop_hover_cursor_if_hovering(&ctx);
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
