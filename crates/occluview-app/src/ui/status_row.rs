use eframe::egui;

const STATUS_HEIGHT_PX: f32 = 22.0;
/// Clears the scale-bar label.
const STATUS_BOTTOM_OFFSET_PX: f32 = 44.0;
const STATUS_MAX_WIDTH_PX: f32 = 360.0;

/// Bottom-left status row above the scale bar.
pub(crate) fn status_overlay_rect(viewport_rect: egui::Rect) -> egui::Rect {
    let width = (viewport_rect.width() - 28.0).clamp(0.0, STATUS_MAX_WIDTH_PX);
    let row_bottom = viewport_rect.bottom() - STATUS_BOTTOM_OFFSET_PX;
    egui::Rect::from_min_size(
        egui::pos2(viewport_rect.left() + 14.0, row_bottom - STATUS_HEIGHT_PX),
        egui::vec2(width, STATUS_HEIGHT_PX),
    )
}
