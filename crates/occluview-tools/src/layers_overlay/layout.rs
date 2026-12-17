//! Layers panel sizing and placement within the viewport.

use eframe::egui;

pub(super) use crate::ui::theme::metrics::{
    LAYER_OVERLAY_BOTTOM_RESERVE_PX, LAYER_OVERLAY_HEADER_HEIGHT_PX, LAYER_OVERLAY_MIN_WIDTH_PX,
    LAYER_OVERLAY_TOP_OFFSET_PX, LAYER_OVERLAY_VIEWPORT_MARGIN_PX, LAYER_OVERLAY_WIDTH_MAX_PX,
    LAYER_OVERLAY_WIDTH_MIN_PX, LAYER_OVERLAY_WIDTH_RATIO, LAYER_ROW_CONTROL_HEIGHT_PX,
    LAYER_ROW_EYE_WIDTH_PX, LAYER_ROW_GAP_PX, LAYER_ROW_HEIGHT_PX, LAYER_ROW_REMOVE_GAP_PX,
    LAYER_ROW_REMOVE_WIDTH_PX, LAYER_ROW_SLIDER_WIDTH_PX, LAYER_ROW_TINT_WIDTH_PX,
    LAYER_SCENE_FOOTER_BUTTON_HEIGHT_PX, LAYER_SCENE_FOOTER_HEIGHT_PX,
};

/// Derived width of the eye, slider, tint and remove controls with their gaps, in points.
const LAYER_ROW_CONTROL_WIDTH_PX: f32 = LAYER_ROW_EYE_WIDTH_PX
    + LAYER_ROW_SLIDER_WIDTH_PX
    + LAYER_ROW_TINT_WIDTH_PX
    + LAYER_ROW_REMOVE_WIDTH_PX
    + LAYER_ROW_GAP_PX * 3.0
    + LAYER_ROW_REMOVE_GAP_PX;

/// Fixed chrome height: frame top inset, heading and footer; rows get the rest.
pub(super) const LAYER_OVERLAY_CHROME_HEIGHT_PX: f32 = crate::ui::theme::metrics::SPACE_XL
    + LAYER_OVERLAY_HEADER_HEIGHT_PX
    + LAYER_SCENE_FOOTER_HEIGHT_PX;

/// Full height for `layer_count` rows without scrolling; an empty scene reserves
/// one row. Viewport-independent.
pub fn layer_overlay_desired_height(layer_count: usize) -> f32 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "The layer count is a small UI value; layout height tolerates rounding."
    )]
    let rows = layer_count.max(1) as f32;
    LAYER_OVERLAY_CHROME_HEIGHT_PX + LAYER_ROW_HEIGHT_PX * rows
}

/// Size to content, capped above the bottom band.
pub fn layer_overlay_rect(viewport_rect: egui::Rect, layer_count: usize) -> egui::Rect {
    layer_overlay_rect_for_state(viewport_rect, layer_count, true)
}

/// Fixed corner for the shared Layers panel; the footer survives collapse.
pub(super) fn layer_overlay_rect_for_state(
    viewport_rect: egui::Rect,
    layer_count: usize,
    expanded: bool,
) -> egui::Rect {
    if !viewport_rect.is_finite() {
        return egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::ZERO);
    }
    let offset = LAYER_OVERLAY_TOP_OFFSET_PX
        .min(viewport_rect.width().max(0.0))
        .min(viewport_rect.height().max(0.0));
    let max_width =
        (viewport_rect.width() - LAYER_OVERLAY_VIEWPORT_MARGIN_PX).max(LAYER_OVERLAY_MIN_WIDTH_PX);
    let width = (viewport_rect.width() * LAYER_OVERLAY_WIDTH_RATIO)
        .clamp(LAYER_OVERLAY_WIDTH_MIN_PX, LAYER_OVERLAY_WIDTH_MAX_PX)
        .min(max_width)
        // On a tiny window the viewport wins so the panel stays inside it.
        .min((viewport_rect.width() - offset).max(0.0));
    let min_height = LAYER_OVERLAY_CHROME_HEIGHT_PX;
    let max_height =
        (viewport_rect.height() - offset - LAYER_OVERLAY_BOTTOM_RESERVE_PX).max(min_height);
    let desired_height = if expanded {
        layer_overlay_desired_height(layer_count)
    } else {
        LAYER_OVERLAY_CHROME_HEIGHT_PX
    };
    let height = desired_height
        .clamp(min_height, max_height)
        .min((viewport_rect.height() - offset).max(0.0));
    egui::Rect::from_min_size(
        viewport_rect.min + egui::vec2(offset, offset),
        egui::vec2(width, height),
    )
}

/// Width left for the layer name after the fixed control columns.
pub(super) fn layer_name_width(row_width: f32) -> f32 {
    (row_width - LAYER_ROW_CONTROL_WIDTH_PX).max(0.0)
}

#[cfg(test)]
mod tests;
