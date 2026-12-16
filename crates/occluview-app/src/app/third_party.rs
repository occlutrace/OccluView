//! Third-party Rust, native code and asset licenses, readable from About.

use std::sync::OnceLock;

use eframe::egui;

use crate::i18n::message_id;
use crate::ui::icons::AppIcon;
use crate::ui::modal_surface::show_information_modal;
use crate::ui::theme;

use super::SceneContext;
use super::information_dialog::InformationDialog;

const THIRD_PARTY_NOTICES: &str = include_str!("../../../../docs/legal/THIRD-PARTY-NOTICES.md");

const NATIVE_NOTICES: &str = include_str!("../../../../docs/legal/THIRD-PARTY-NOTICES-NATIVE.md");

/// Width of the third-party notices dialog in points.
const THIRD_PARTY_DIALOG_WIDTH: f32 = 560.0;
/// Height of the third-party notices dialog in points.
const THIRD_PARTY_DIALOG_HEIGHT: f32 = 420.0;
/// Font size of the third-party notices rows in points.
const THIRD_PARTY_ROW_FONT_SIZE: f32 = 11.0;
/// Vertical space reserved for the third-party notices header in points.
const THIRD_PARTY_HEIGHT_RESERVE: f32 = 180.0;
/// Minimum height of the third-party notices scroll area in points.
const THIRD_PARTY_MIN_HEIGHT: f32 = 48.0;
/// Maximum height of the third-party notices scroll area in points.
const THIRD_PARTY_MAX_HEIGHT: f32 = 320.0;

fn notice_lines() -> &'static [&'static str] {
    static LINES: OnceLock<Vec<&'static str>> = OnceLock::new();
    LINES.get_or_init(|| {
        THIRD_PARTY_NOTICES
            .lines()
            .chain(std::iter::once(""))
            .chain(NATIVE_NOTICES.lines())
            .collect()
    })
}

impl SceneContext<'_> {
    /// Show the third-party notices modal when the information dialog selects it.
    pub(super) fn show_third_party_window(&mut self, ctx: &egui::Context) {
        if self.ui.information_dialog != InformationDialog::ThirdPartyNotices {
            return;
        }
        let mut close = false;
        let close_label = self.ui.locale.tr(message_id!("help-close"));
        let modal_response = show_information_modal(
            ctx,
            egui::Id::new("occluview-third-party-notices-v2"),
            egui::vec2(THIRD_PARTY_DIALOG_WIDTH, THIRD_PARTY_DIALOG_HEIGHT),
            &close_label,
            |ui| {
                theme::dialog_header(
                    ui,
                    &self.ui.locale.tr(message_id!("about-licenses")),
                    AppIcon::Licenses,
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(&close_label).clicked() {
                        close = true;
                    }
                });
                let lines = notice_lines();
                // Row height must match the 11 pt rows, or scrolling misaligns.
                let row_height = ui.fonts_mut(|fonts| {
                    fonts.row_height(&egui::FontId::monospace(THIRD_PARTY_ROW_FONT_SIZE))
                });
                egui::ScrollArea::both()
                    .max_height(
                        (ui.ctx().content_rect().height() - THIRD_PARTY_HEIGHT_RESERVE)
                            .clamp(THIRD_PARTY_MIN_HEIGHT, THIRD_PARTY_MAX_HEIGHT),
                    )
                    .auto_shrink([false, false])
                    .show_rows(ui, row_height, lines.len(), |ui, rows| {
                        // License text is preformatted; do not wrap it.
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        for line in &lines[rows] {
                            ui.label(
                                egui::RichText::new(*line)
                                    .monospace()
                                    .size(THIRD_PARTY_ROW_FONT_SIZE)
                                    .color(theme::ThemeTokens::from_context(ctx).text_weak()),
                            );
                        }
                    });
            },
        );

        if close || modal_response.should_close() {
            self.ui.information_dialog = InformationDialog::None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_notices_are_embedded_and_carry_the_font_licenses() {
        assert!(
            THIRD_PARTY_NOTICES.len() > 10_000,
            "the embedded notices are implausibly small"
        );
        assert!(THIRD_PARTY_NOTICES.contains("SIL OPEN FONT LICENSE"));
        assert!(THIRD_PARTY_NOTICES.contains("UBUNTU FONT LICENCE"));
    }

    #[test]
    fn no_first_party_crate_attributes_itself() {
        assert!(
            !notice_lines()
                .iter()
                .any(|line| line.starts_with("- occluview")),
            "a first-party crate leaked into the third-party notices"
        );
    }

    #[test]
    fn license_view_includes_vendored_icon_attribution() {
        let visible_text = notice_lines().join("\n");
        assert!(visible_text.contains("Lucide Contributors 2025"));
        assert!(visible_text.contains("Copyright (c) 2013-2023 Cole Bemis"));
        assert!(visible_text.contains("ISC License"));
        assert!(visible_text.contains("The MIT License (MIT) (for portions derived from Feather)"));
    }
}
