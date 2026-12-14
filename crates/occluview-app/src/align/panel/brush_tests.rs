use eframe::egui;

use super::{brush_default_pos, WINDOW_WIDTH};
use crate::align::panel::{panel_default_pos, WINDOW_WIDTH as ALIGN_WINDOW_WIDTH};

#[test]
fn the_brush_window_opens_clear_of_the_align_window() {
    for width in [600.0, 1024.0, 1600.0] {
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 768.0));
        let align = egui::Rect::from_min_size(
            panel_default_pos(viewport, 2),
            egui::vec2(ALIGN_WINDOW_WIDTH, 400.0),
        );
        let brush = egui::Rect::from_min_size(
            brush_default_pos(viewport),
            egui::vec2(WINDOW_WIDTH, 300.0),
        );
        assert!(
            !brush.intersects(align),
            "{width}: brush {brush:?} covers the align window {align:?}"
        );
    }
}
