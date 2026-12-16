//! Paints the camera-scaled viewport scale bar and its localized unit label.

use eframe::egui;
use occluview_core::Camera;

use crate::align::drag::mm_per_pixel;
use crate::i18n::{LocaleManager, message_id};
use crate::settings::{UnitDisplay, ViewportBackground};
use crate::ui::scale_bar::ScaleBar;
use crate::ui::theme::{viewport_ink, viewport_ink_halo};

/// Margin from the viewport edges in points.
const SCALE_BAR_MARGIN: f32 = 16.0;
/// Minimum horizontal space needed to draw the scale bar in points.
const SCALE_BAR_MIN_WIDTH: f32 = 64.0;
/// Half height of the scale bar end ticks in points.
const SCALE_BAR_TICK_HEIGHT: f32 = 6.0;
/// Halo stroke width behind the scale bar in points.
const SCALE_BAR_HALO_STROKE: f32 = 4.0;
/// Vertical offset of the scale bar label above the bar in points.
const SCALE_BAR_LABEL_OFFSET_Y: f32 = 22.0;
/// Font size of the scale bar label in points.
const SCALE_BAR_LABEL_FONT_SIZE: f32 = 13.0;

/// Draw the camera-scaled scale bar in the viewport's bottom-left corner.
/// Draws nothing when the scale is invalid or the bar does not fit inside the margins.
pub(super) struct ScaleBarPaint<'a> {
    pub(super) image_rect: egui::Rect,
    pub(super) camera: &'a Camera,
    pub(super) unit: UnitDisplay,
    pub(super) background: ViewportBackground,
    pub(super) locale: &'a LocaleManager,
}

pub(super) fn paint_scale_bar(ui: &egui::Ui, paint: ScaleBarPaint<'_>) {
    let ScaleBarPaint {
        image_rect,
        camera,
        unit,
        background,
        locale,
    } = paint;
    let mm_per_px = mm_per_pixel(camera.orthographic_height, image_rect.height());
    let Some(bar) = ScaleBar::for_mm_per_px(mm_per_px) else {
        return;
    };

    let margin = SCALE_BAR_MARGIN;
    let max_width = image_rect.width() - margin * 2.0;
    if max_width < SCALE_BAR_MIN_WIDTH || bar.width_px > max_width {
        return;
    }

    let x0 = image_rect.left() + margin;
    let x1 = x0 + bar.width_px;
    let y = image_rect.bottom() - margin;
    let tick = SCALE_BAR_TICK_HEIGHT;
    let painter = ui.painter();
    let viewport_is_dark = background.is_dark();
    let halo = egui::Stroke::new(SCALE_BAR_HALO_STROKE, viewport_ink_halo(viewport_is_dark));
    let line = egui::Stroke::new(2.0_f32, viewport_ink(viewport_is_dark));
    for stroke in [halo, line] {
        painter.line_segment([egui::pos2(x0, y), egui::pos2(x1, y)], stroke);
        painter.line_segment([egui::pos2(x0, y - tick), egui::pos2(x0, y + tick)], stroke);
        painter.line_segment([egui::pos2(x1, y - tick), egui::pos2(x1, y + tick)], stroke);
    }
    painter.text(
        egui::pos2(x0, y - SCALE_BAR_LABEL_OFFSET_Y),
        egui::Align2::LEFT_TOP,
        bar.label(
            unit,
            locale.number_format(),
            &scale_bar_unit_suffix(unit, locale),
        ),
        egui::FontId::proportional(SCALE_BAR_LABEL_FONT_SIZE),
        viewport_ink(viewport_is_dark),
    );
}

fn scale_bar_unit_suffix(unit: UnitDisplay, locale: &LocaleManager) -> String {
    locale.tr(match unit {
        UnitDisplay::Millimeters => message_id!("unit-mm-suffix"),
        UnitDisplay::Inches => message_id!("unit-inches-suffix"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_bar_suffix_follows_the_active_catalog() {
        let locale = LocaleManager::for_tests_in(&["ru"]);
        assert_eq!(
            scale_bar_unit_suffix(UnitDisplay::Millimeters, &locale),
            "мм"
        );
        assert_eq!(scale_bar_unit_suffix(UnitDisplay::Inches, &locale), "дюйм");
    }
}
