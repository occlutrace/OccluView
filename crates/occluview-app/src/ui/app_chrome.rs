use eframe::egui;

pub(crate) use crate::ui::status_row::status_overlay_rect;
pub(crate) use crate::ui::ui_theme::viewer_visuals;

pub(crate) fn load_app_logo_color_image() -> Option<egui::ColorImage> {
    let image = image::load_from_memory(include_bytes!("../../assets/windows/occluview.png"))
        .ok()?
        .to_rgba8();
    let (width, height) = image.dimensions();
    let rgba = image.into_raw();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        &rgba,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_settings::ThemePreference;

    fn assert_near(left: f32, right: f32) {
        assert!(
            (left - right).abs() < f32::EPSILON,
            "left={left}, right={right}"
        );
    }

    #[test]
    fn viewer_visuals_keep_the_established_corner_and_shadow_geometry() {
        let visuals = viewer_visuals(ThemePreference::Light);

        assert_eq!(visuals.window_corner_radius, egui::CornerRadius::same(10));
        assert_eq!(visuals.menu_corner_radius, egui::CornerRadius::same(8));
        assert_eq!(visuals.popup_shadow.offset, [0, 3]);
        assert_eq!(visuals.popup_shadow.blur, 12);
        assert_eq!(visuals.popup_shadow.spread, 0);
        for widget in [
            visuals.widgets.inactive,
            visuals.widgets.hovered,
            visuals.widgets.active,
        ] {
            assert_eq!(widget.corner_radius, egui::CornerRadius::same(4));
        }
    }

    #[test]
    fn dark_theme_keeps_the_same_geometry_with_dark_surfaces() {
        let visuals = viewer_visuals(ThemePreference::Dark);

        assert_eq!(visuals.window_corner_radius, egui::CornerRadius::same(10));
        assert_eq!(visuals.popup_shadow.blur, 12);
        assert_ne!(
            visuals.widgets.inactive.weak_bg_fill,
            egui::Color32::from_rgb(236, 239, 243),
            "dark theme must not keep the light resting fill"
        );
    }

    #[test]
    fn status_overlay_is_compact_and_clear_of_the_scale_bar() {
        let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1200.0, 800.0));

        let rect = status_overlay_rect(viewport);

        assert_near(rect.left(), 14.0);
        // 44 px keeps the row above the scale-bar label, whose top is at
        // bottom - 38.
        assert_near(rect.bottom(), 756.0);
        assert!(rect.height() <= 22.0);
        assert!(rect.width() <= 360.0);
        assert!(viewport.contains_rect(rect));
    }

    #[test]
    fn status_overlay_clears_the_scale_bar_band() {
        // The status row and the scale bar share the bottom-left corner; the row
        // must stay above the ruler. The scale bar's tallest pixel is its mm
        // label, at bottom - 16 (bar line) - 22 (label offset in
        // `paint_scale_bar`).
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
