//! The shared chip button: a rounded plate with an optional glyph and a label.

use eframe::egui;

use crate::ui::icons::AppIcon;
use crate::ui::theme;

/// Height of one chip control, in points.
pub(crate) const CHIP_HEIGHT: f32 = 26.0;

/// Corner radius of the chip and the fit and commit buttons.
pub(crate) const CHIP_ROUNDING: f32 = 5.0;

/// A compact control: optional glyph, then a label, on a rounded plate.
#[expect(
    clippy::too_many_arguments,
    reason = "Chip controls take their width, icon, labels, and two state flags."
)]
pub(crate) fn chip(
    ui: &mut egui::Ui,
    width: f32,
    icon: Option<AppIcon>,
    label: &str,
    enabled: bool,
    active: bool,
) -> egui::Response {
    chip_with_accessibility(ui, width, icon, label, label, enabled, active)
}

/// An icon-only chip with a separate label for AccessKit.
#[expect(
    clippy::too_many_arguments,
    reason = "Chip controls take their width, icon, labels, and two state flags."
)]
pub(crate) fn compact_icon_chip(
    ui: &mut egui::Ui,
    width: f32,
    icon: AppIcon,
    accessibility_label: &str,
    enabled: bool,
    active: bool,
) -> egui::Response {
    chip_with_accessibility(
        ui,
        width,
        Some(icon),
        "",
        accessibility_label,
        enabled,
        active,
    )
}

/// Shared chip painter. Visual and semantic labels stay separate so icon-only chips
/// still expose a name to AccessKit.
#[expect(
    clippy::too_many_arguments,
    reason = "Chip controls take their width, icon, labels, and two state flags."
)]
fn chip_with_accessibility(
    ui: &mut egui::Ui,
    width: f32,
    icon: Option<AppIcon>,
    label: &str,
    accessibility_label: &str,
    enabled: bool,
    active: bool,
) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui
        .add_enabled_ui(enabled, |ui| {
            ui.allocate_exact_size(egui::vec2(width, CHIP_HEIGHT), sense)
        })
        .inner;
    let ink = if enabled {
        if active {
            theme::ThemeTokens::from_ui(ui).accent()
        } else {
            theme::ThemeTokens::from_ui(ui).text()
        }
    } else {
        ui.visuals().weak_text_color()
    };
    let painter = ui.painter();
    if enabled && active {
        painter.rect_filled(
            rect,
            CHIP_ROUNDING,
            theme::ThemeTokens::from_ui(ui)
                .accent()
                .gamma_multiply(0.16),
        );
    } else if enabled && response.hovered() {
        painter.rect_filled(
            rect,
            CHIP_ROUNDING,
            theme::ThemeTokens::from_ui(ui)
                .accent()
                .gamma_multiply(0.08),
        );
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            CHIP_ROUNDING,
            egui::Stroke::new(1.2_f32, theme::ThemeTokens::from_ui(ui).accent()),
            egui::StrokeKind::Inside,
        );
    }
    painter.rect_stroke(
        rect,
        CHIP_ROUNDING,
        egui::Stroke::new(
            1.0_f32,
            ink.gamma_multiply(if active { 0.70 } else { 0.30 }),
        ),
        egui::StrokeKind::Middle,
    );
    let font = egui::FontId::proportional(11.5);
    match (icon, label.is_empty()) {
        (Some(icon), true) => {
            let glyph = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(16.0));
            crate::ui::icons::paint(painter, glyph, icon, ink);
        }
        (Some(icon), false) => {
            let text_width = painter
                .layout_no_wrap(label.to_owned(), font.clone(), ink)
                .rect
                .width();
            let glyph_side = 15.0;
            let block = glyph_side + 5.0 + text_width;
            let left = rect.center().x - block / 2.0;
            let glyph = egui::Rect::from_center_size(
                egui::pos2(left + glyph_side / 2.0, rect.center().y),
                egui::Vec2::splat(glyph_side),
            );
            crate::ui::icons::paint(painter, glyph, icon, ink);
            painter.text(
                egui::pos2(glyph.right() + 5.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                font,
                ink,
            );
        }
        (None, _) => {
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, label, font, ink);
        }
    }
    crate::ui::accessibility::button(&response, accessibility_label, enabled, Some(active));
    response
}
