//! Shared controls for the mesh editor overlay: cells, buttons and row widths.

use eframe::egui;

use crate::ui::icons::AppIcon;
use crate::ui::theme::metrics;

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
        egui::vec2(cell.width, metrics::WINDOW_CONTROL_HEIGHT_PX),
        IconCell {
            icon: cell.icon,
            label: cell.label,
            tooltip: cell.tooltip,
            enabled: cell.enabled,
            active: cell.active,
        },
    )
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
}

#[cfg(test)]
mod tests;
