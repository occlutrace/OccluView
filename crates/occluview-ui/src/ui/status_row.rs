//! Computes the status row rectangle in the viewport, clear of the scale bar.

use egui;

use crate::ui::theme::metrics::{
    STATUS_BOTTOM_OFFSET_PX, STATUS_HEIGHT_PX, STATUS_MAX_WIDTH_PX, STATUS_SIDE_MARGIN_PX,
    STATUS_VIEWPORT_MARGIN_PX,
};

/// Bottom-left status row above the scale bar.
pub fn status_overlay_rect(viewport_rect: egui::Rect) -> egui::Rect {
    let width = (viewport_rect.width() - STATUS_VIEWPORT_MARGIN_PX).clamp(0.0, STATUS_MAX_WIDTH_PX);
    let row_bottom = viewport_rect.bottom() - STATUS_BOTTOM_OFFSET_PX;
    egui::Rect::from_min_size(
        egui::pos2(
            viewport_rect.left() + STATUS_SIDE_MARGIN_PX,
            row_bottom - STATUS_HEIGHT_PX,
        ),
        egui::vec2(width, STATUS_HEIGHT_PX),
    )
}

#[cfg(test)]
mod tests;
