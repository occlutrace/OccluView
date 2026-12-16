//! Icon-and-caption cell shared by the mesh editor panels.

use eframe::egui::{self, FontId, Pos2, Rect, Response, Sense, Ui, Vec2};

use crate::ui::accessibility::button;
use crate::ui::icons::{AppIcon, paint};
use crate::ui::theme::{ThemeTokens, metrics};

/// Opacity of the active cell fill.
const ACTIVE_FILL_OPACITY: f32 = 0.20;

/// Stroke width of the active cell ring, in points.
const ACTIVE_STROKE_PX: f32 = 1.2;

/// Opacity of the active cell ring.
const ACTIVE_STROKE_OPACITY: f32 = 0.90;

/// Opacity of the hovered cell fill.
const HOVER_FILL_OPACITY: f32 = 0.12;

/// Opacity of the hovered cell ring.
const HOVER_STROKE_OPACITY: f32 = 0.30;

/// Stroke width of the keyboard focus ring, in points.
const FOCUS_STROKE_PX: f32 = 1.5;

/// Content and state of one icon button cell.
pub(super) struct IconCell<'a> {
    pub(super) icon: AppIcon,
    pub(super) label: &'a str,
    pub(super) tooltip: &'a str,
    pub(super) enabled: bool,
    pub(super) active: bool,
}

pub(super) fn icon_button(ui: &mut Ui, size: Vec2, cell: IconCell<'_>) -> Response {
    let sense = if cell.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let tokens = ThemeTokens::from_ui(ui);

    let fg = if !cell.enabled {
        ui.visuals().weak_text_color()
    } else if cell.active {
        tokens.accent()
    } else {
        ui.visuals().widgets.inactive.fg_stroke.color
    };

    let painter = ui.painter();
    if cell.active {
        painter.rect_filled(
            rect,
            metrics::RADIUS_CELL_PX,
            tokens.accent().gamma_multiply(ACTIVE_FILL_OPACITY),
        );
        painter.rect_stroke(
            rect,
            metrics::RADIUS_CELL_PX,
            egui::Stroke::new(
                ACTIVE_STROKE_PX,
                tokens.accent().gamma_multiply(ACTIVE_STROKE_OPACITY),
            ),
            egui::StrokeKind::Middle,
        );
    } else if cell.enabled && response.hovered() {
        painter.rect_filled(
            rect,
            metrics::RADIUS_CELL_PX,
            tokens.accent().gamma_multiply(HOVER_FILL_OPACITY),
        );
        painter.rect_stroke(
            rect,
            metrics::RADIUS_CELL_PX,
            egui::Stroke::new(
                1.0_f32,
                tokens.accent().gamma_multiply(HOVER_STROKE_OPACITY),
            ),
            egui::StrokeKind::Middle,
        );
    }

    let caption_h = metrics::MESH_EDITOR_ICON_CAPTION_HEIGHT_PX;
    let icon_side =
        (rect.width().min(rect.height() - caption_h) - metrics::MESH_EDITOR_ICON_PADDING_PX).clamp(
            metrics::MESH_EDITOR_ICON_MIN_PX,
            metrics::MESH_EDITOR_ICON_MAX_PX,
        );
    let icon_center = Pos2::new(
        rect.center().x,
        rect.top() + metrics::MESH_EDITOR_ICON_INSET_PX + icon_side * 0.5,
    );
    let icon_rect = Rect::from_center_size(icon_center, Vec2::splat(icon_side));
    paint(painter, icon_rect, cell.icon, fg);

    let galley = painter.layout(
        cell.label.to_owned(),
        FontId::proportional(metrics::FONT_MICRO_PX),
        fg,
        rect.width() - metrics::SPACE_TIGHT_PX,
    );
    let caption_pos = Pos2::new(
        rect.center().x - galley.size().x * 0.5,
        rect.bottom() - caption_h + (caption_h - galley.size().y) * 0.5,
    );
    painter.galley(caption_pos, galley, fg);

    if response.has_focus() {
        painter.rect_stroke(
            rect.shrink(1.0),
            metrics::RADIUS_CELL_PX,
            egui::Stroke::new(FOCUS_STROKE_PX, tokens.accent()),
            egui::StrokeKind::Inside,
        );
    }
    button(&response, cell.label, cell.enabled, Some(cell.active));
    response.on_hover_text(cell.tooltip)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL_ICONS: [AppIcon; 16] = [
        AppIcon::Lasso,
        AppIcon::Object,
        AppIcon::SelectAll,
        AppIcon::SelectNone,
        AppIcon::SelectInvert,
        AppIcon::Delete,
        AppIcon::Keep,
        AppIcon::CloseHoles,
        AppIcon::Smooth,
        AppIcon::SculptAdd,
        AppIcon::Cut,
        AppIcon::Separate,
        AppIcon::Undo,
        AppIcon::Redo,
        AppIcon::AlignFit,
        AppIcon::AlignRefine,
    ];

    #[test]
    fn icon_button_renders_in_every_state_without_panicking() {
        egui::__run_test_ui(|ui| {
            for icon in CELL_ICONS {
                for enabled in [false, true] {
                    for active in [false, true] {
                        icon_button(
                            ui,
                            Vec2::new(48.0, 50.0),
                            IconCell {
                                icon,
                                label: "Label",
                                tooltip: "tooltip",
                                enabled,
                                active,
                            },
                        );
                    }
                }
            }
        });
    }
}
