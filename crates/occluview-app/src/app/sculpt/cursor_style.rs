//! Colour, height and action of the sculpt cursor per brush mode.

use super::super::egui;
use crate::sculpt::sculpt_kernel::BrushMode;
use occluview_render::sculpt_tool_length;

const SCULPT_IRON_HEIGHT_SHARE: f32 = 0.22;

/// Cursor colour per brush mode.
pub(super) fn sculpt_cursor_color(mode: BrushMode) -> egui::Color32 {
    match mode {
        BrushMode::Add => egui::Color32::from_rgb(22, 136, 74),
        BrushMode::Remove => egui::Color32::from_rgb(194, 58, 46),
        BrushMode::Relax => egui::Color32::from_rgb(43, 102, 177),
        BrushMode::Smooth => egui::Color32::from_rgb(60, 67, 72),
    }
}

/// Brush colour in linear space, washed 75% toward white so it stays a pale
/// mark on a lit surface.
pub(super) fn sculpt_cursor_linear_rgba(color: egui::Color32) -> [f32; 4] {
    /// Share of the way to white, in linear space.
    const WHITE_WASH: f32 = 0.75;
    let linear = egui::Rgba::from(color);
    let washed = |channel: f32| channel + (1.0 - channel) * WHITE_WASH;
    [
        washed(linear.r()),
        washed(linear.g()),
        washed(linear.b()),
        linear.a(),
    ]
}

pub(super) fn sculpt_cursor_height(mode: BrushMode, strength: f32, radius: f32) -> f32 {
    if matches!(mode, BrushMode::Add | BrushMode::Remove) {
        sculpt_tool_length(strength) * radius.max(0.05)
    } else {
        (radius * SCULPT_IRON_HEIGHT_SHARE).max(0.05)
    }
}

pub(super) fn sculpt_cursor_action(mode: BrushMode) -> [f32; 2] {
    match mode {
        BrushMode::Add => [0.0, 0.0],
        BrushMode::Remove => [1.0, 0.0],
        BrushMode::Relax | BrushMode::Smooth => [0.0, 1.0],
    }
}
