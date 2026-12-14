use eframe::egui;

use crate::mesh_editor::icons;
use crate::ui::icons::AppIcon;
use crate::ui::ui_theme::{self, RADIUS_CELL};

/// Height of one tool cell in pixels; text buttons share it.
pub(super) const ROW_H: f32 = 46.0;

/// One icon-and-caption tool cell with the shared row height.
#[expect(clippy::too_many_arguments, reason = "the cell needs its glyph, accessible label, tooltip, width and two flags")]
pub(super) fn tool_cell(
    ui: &mut egui::Ui,
    width: f32,
    glyph: AppIcon,
    label: &str,
    tooltip: &str,
    enabled: bool,
    active: bool,
) -> egui::Response {
    icons::icon_button(
        ui,
        egui::vec2(width, ROW_H),
        glyph,
        label,
        tooltip,
        enabled,
        active,
    )
}

/// Text-only session button; `primary` renders the solid accent commit style.
pub(super) fn text_button(
    ui: &mut egui::Ui,
    width: f32,
    label: &str,
    enabled: bool,
    primary: bool,
) -> egui::Response {
    let button = if primary {
        egui::Button::new(
            egui::RichText::new(label)
                .color(ui_theme::ThemeTokens::from_ui(ui).on_accent())
                .strong(),
        )
        .fill(ui_theme::ThemeTokens::from_ui(ui).accent())
        .corner_radius(RADIUS_CELL)
    } else {
        egui::Button::new(label).corner_radius(RADIUS_CELL)
    }
    .min_size(egui::vec2(width, ROW_H));
    ui.add_enabled(enabled, button)
}
