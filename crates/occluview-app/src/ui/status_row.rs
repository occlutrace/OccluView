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

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_near(left: f32, right: f32) {
        assert!(
            (left - right).abs() < f32::EPSILON,
            "left={left}, right={right}"
        );
    }

    #[test]
    fn status_overlay_is_compact_and_clear_of_the_scale_bar() {
        let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1200.0, 800.0));

        let rect = status_overlay_rect(viewport);

        assert_near(rect.left(), 14.0);
        assert_near(rect.bottom(), 756.0);
        assert!(rect.height() <= 22.0);
        assert!(rect.width() <= 360.0);
        assert!(viewport.contains_rect(rect));
    }

    #[test]
    fn status_overlay_clears_the_scale_bar_band() {
        for size in [
            egui::vec2(1200.0, 800.0),
            egui::vec2(640.0, 480.0),
            egui::vec2(2000.0, 1100.0),
        ] {
            let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size);
            let rect = status_overlay_rect(viewport);
            let scale_bar_label_top = viewport.bottom() - (16.0 + 22.0);
            assert!(
                rect.bottom() <= scale_bar_label_top,
                "status pill (bottom={}) must clear the scale bar label top ({})",
                rect.bottom(),
                scale_bar_label_top
            );
            assert_near(rect.left(), 14.0);
            assert!(viewport.contains_rect(rect));
        }
    }
}
