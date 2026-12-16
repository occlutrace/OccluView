//! Shared controls for the mesh editor overlay: tool cells, buttons and headings.

use eframe::egui;

use crate::i18n::{LocaleManager, MessageId};
use crate::ui::icons::AppIcon;
use crate::ui::theme::{ThemeTokens, metrics};

use super::icon_cell::{self, IconCell};

/// Content and state of one icon cell button.
pub(super) struct ToolCell<'a> {
    pub(super) width: f32,
    pub(super) icon: AppIcon,
    pub(super) label: &'a str,
    pub(super) tooltip: &'a str,
    pub(super) enabled: bool,
    pub(super) active: bool,
}

pub(super) fn tool_cell(ui: &mut egui::Ui, cell: ToolCell<'_>) -> egui::Response {
    icon_cell::icon_button(
        ui,
        egui::vec2(cell.width, metrics::MESH_EDITOR_CELL_HEIGHT_PX),
        IconCell {
            icon: cell.icon,
            label: cell.label,
            tooltip: cell.tooltip,
            enabled: cell.enabled,
            active: cell.active,
        },
    )
}

pub(super) fn text_button(
    ui: &mut egui::Ui,
    width: f32,
    label: &str,
    enabled: bool,
    primary: bool,
) -> egui::Response {
    let tokens = ThemeTokens::from_ui(ui);
    let button = if primary {
        egui::Button::new(
            egui::RichText::new(label)
                .color(tokens.on_accent())
                .strong(),
        )
        .fill(tokens.accent())
        .corner_radius(metrics::RADIUS_CELL_PX)
    } else {
        egui::Button::new(label).corner_radius(metrics::RADIUS_CELL_PX)
    }
    .min_size(egui::vec2(width, metrics::MESH_EDITOR_CELL_HEIGHT_PX));
    ui.add_enabled(enabled, button)
}

pub(super) fn section_heading(ui: &mut egui::Ui, locale: &LocaleManager, title_key: MessageId) {
    ui.add_space(metrics::SPACE_SMALL_PX);
    ui.horizontal(|ui| {
        let label_color = ui.visuals().weak_text_color();
        ui.label(
            egui::RichText::new(locale.tr(title_key))
                .size(metrics::FONT_MICRO_PX)
                .color(label_color),
        );
        let avail = ui.available_width();
        if avail > metrics::SPACE_MEDIUM_PX {
            let hairline = ui.visuals().widgets.noninteractive.bg_stroke;
            let (line_rect, _) =
                ui.allocate_exact_size(egui::vec2(avail, 1.0), egui::Sense::hover());
            ui.painter()
                .hline(line_rect.x_range(), line_rect.center().y, hairline);
        }
    });
    ui.add_space(metrics::SPACE_TIGHT_PX);
}

#[expect(
    clippy::cast_precision_loss,
    reason = "row counts are 2 to 4, exactly representable in f32"
)]
fn cell_width(available: f32, count: usize, spacing: f32) -> f32 {
    let denominator = count.max(1) as f32;
    ((available - spacing * (denominator - 1.0)) / denominator)
        .max(metrics::MESH_EDITOR_MIN_CELL_WIDTH_PX)
}

pub(super) fn cell_row(
    ui: &mut egui::Ui,
    count: usize,
    add_contents: impl FnOnce(&mut egui::Ui, f32),
) {
    ui.horizontal(|ui| {
        let spacing = ui.spacing().item_spacing.x;
        let width = cell_width(ui.available_width(), count, spacing);
        add_contents(ui, width);
    });
    ui.add_space(metrics::SPACE_TIGHT_PX);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cell_width_splits_a_row_into_equal_columns() {
        let width = cell_width(212.0, 4, 6.0);
        assert!((width - 48.5).abs() < 0.01, "unexpected cell width {width}");
        assert!((4.0 * width + 3.0 * 6.0 - 212.0).abs() < 0.01);
        assert!(
            cell_width(212.0, 3, 6.0) > cell_width(212.0, 4, 6.0),
            "fewer controls in the same row means wider cells"
        );
        assert!(
            cell_width(212.0, 4, 6.0) > cell_width(212.0, 4, 12.0),
            "a wider gap leaves less for each cell"
        );
        assert!(
            cell_width(300.0, 4, 6.0) > cell_width(212.0, 4, 6.0),
            "a wider row means wider cells"
        );
    }

    #[test]
    fn cell_width_never_collapses_below_a_legible_minimum() {
        assert!(cell_width(10.0, 4, 6.0) >= 24.0);
    }
}
