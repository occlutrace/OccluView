//! The shared chip button: a rounded plate with an optional glyph and a label.

use eframe::egui;

use crate::ui::icons::AppIcon;
use crate::ui::theme;

/// Height of one chip control, in points.
pub(crate) const CHIP_HEIGHT: f32 = theme::metrics::CHIP_HEIGHT_PX;

/// Corner radius of the chip and the fit and commit buttons.
pub(crate) const CHIP_ROUNDING: f32 = theme::metrics::RADIUS_CHIP_PX;

/// Visual and semantic content of one chip.
struct ChipSpec<'a> {
    width: f32,
    icon: Option<AppIcon>,
    label: &'a str,
    accessibility_label: &'a str,
    enabled: bool,
    active: bool,
}

/// Enabled and active state for one chip control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ChipState {
    enabled: bool,
    active: bool,
}

impl ChipState {
    pub(crate) const fn new(enabled: bool, active: bool) -> Self {
        Self { enabled, active }
    }
}

/// A compact control: optional glyph, then a label, on a rounded plate.
pub(crate) fn chip(
    ui: &mut egui::Ui,
    width: f32,
    icon: Option<AppIcon>,
    label: &str,
    state: ChipState,
) -> egui::Response {
    chip_with_accessibility(
        ui,
        ChipSpec {
            width,
            icon,
            label,
            accessibility_label: label,
            enabled: state.enabled,
            active: state.active,
        },
    )
}

/// An icon-only chip with a separate label for AccessKit.
pub(crate) fn compact_icon_chip(
    ui: &mut egui::Ui,
    width: f32,
    icon: AppIcon,
    accessibility_label: &str,
    state: ChipState,
) -> egui::Response {
    chip_with_accessibility(
        ui,
        ChipSpec {
            width,
            icon: Some(icon),
            label: "",
            accessibility_label,
            enabled: state.enabled,
            active: state.active,
        },
    )
}

/// Shared chip painter. Visual and semantic labels stay separate so icon-only chips
/// still expose a name to AccessKit.
fn chip_with_accessibility(ui: &mut egui::Ui, spec: ChipSpec<'_>) -> egui::Response {
    let tokens = theme::ThemeTokens::from_ui(ui);
    let sense = if spec.enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui
        .add_enabled_ui(spec.enabled, |ui| {
            ui.allocate_exact_size(egui::vec2(spec.width, CHIP_HEIGHT), sense)
        })
        .inner;
    let ink = if spec.enabled {
        if spec.active {
            tokens.accent()
        } else {
            tokens.text()
        }
    } else {
        ui.visuals().weak_text_color()
    };
    let painter = ui.painter();
    if spec.enabled && spec.active {
        painter.rect_filled(rect, CHIP_ROUNDING, tokens.accent().gamma_multiply(0.16));
    } else if spec.enabled && response.hovered() {
        painter.rect_filled(rect, CHIP_ROUNDING, tokens.accent().gamma_multiply(0.08));
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            CHIP_ROUNDING,
            egui::Stroke::new(theme::metrics::FOCUS_STROKE_PX, tokens.accent()),
            egui::StrokeKind::Inside,
        );
    }
    painter.rect_stroke(
        rect,
        CHIP_ROUNDING,
        egui::Stroke::new(
            1.0_f32,
            ink.gamma_multiply(if spec.active { 0.70 } else { 0.30 }),
        ),
        egui::StrokeKind::Middle,
    );
    let font = egui::FontId::proportional(theme::metrics::FONT_BODY_PX);
    match (spec.icon, spec.label.is_empty()) {
        (Some(icon), true) => {
            let glyph = egui::Rect::from_center_size(
                rect.center(),
                egui::Vec2::splat(theme::metrics::CHIP_ICON_ONLY_PX),
            );
            crate::ui::icons::paint(painter, glyph, icon, ink);
        }
        (Some(icon), false) => {
            let text_width = painter
                .layout_no_wrap(spec.label.to_owned(), font.clone(), ink)
                .rect
                .width();
            let glyph_side = theme::metrics::CHIP_GLYPH_PX;
            let block = glyph_side + theme::metrics::CHIP_GLYPH_GAP_PX + text_width;
            let left = rect.center().x - block / 2.0;
            let glyph = egui::Rect::from_center_size(
                egui::pos2(left + glyph_side / 2.0, rect.center().y),
                egui::Vec2::splat(glyph_side),
            );
            crate::ui::icons::paint(painter, glyph, icon, ink);
            painter.text(
                egui::pos2(
                    glyph.right() + theme::metrics::CHIP_GLYPH_GAP_PX,
                    rect.center().y,
                ),
                egui::Align2::LEFT_CENTER,
                spec.label,
                font,
                ink,
            );
        }
        (None, _) => {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                spec.label,
                font,
                ink,
            );
        }
    }
    crate::ui::accessibility::button(
        &response,
        spec.accessibility_label,
        spec.enabled,
        Some(spec.active),
    );
    response
}
