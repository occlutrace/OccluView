//! Color, height and action of the sculpt cursor per brush mode.

use eframe::egui;
use occluview_render::sculpt_tool_length;
use crate::sculpt::kernel::BrushMode;

/// Height of the flat Relax and Smooth bodies as a share of the brush radius.
const SCULPT_FLAT_HEIGHT_SHARE: f32 = 0.22;

/// sRGB color that names one brush mode.
pub(super) fn sculpt_cursor_color(mode: BrushMode) -> egui::Color32 {
    match mode {
        BrushMode::Add => egui::Color32::from_rgb(22, 136, 74),
        BrushMode::Remove => egui::Color32::from_rgb(194, 58, 46),
        BrushMode::Relax => egui::Color32::from_rgb(43, 102, 177),
        BrushMode::Smooth => egui::Color32::from_rgb(60, 67, 72),
    }
}

/// Linear RGBA of `color` mixed three quarters toward white.
pub(super) fn sculpt_cursor_linear_rgba(color: egui::Color32) -> [f32; 4] {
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

/// Tool height in world millimetres. The pointed bodies (Add, Remove) use
/// `sculpt_tool_length(strength)` times the radius, floored at a 0.05 mm radius; the flat
/// bodies (Relax, Smooth) use `SCULPT_FLAT_HEIGHT_SHARE` of the radius, floored at 0.05 mm.
pub(super) fn sculpt_cursor_height(mode: BrushMode, strength: f32, radius: f32) -> f32 {
    if matches!(mode, BrushMode::Add | BrushMode::Remove) {
        sculpt_tool_length(strength) * radius.max(0.05)
    } else {
        (radius * SCULPT_FLAT_HEIGHT_SHARE).max(0.05)
    }
}

/// Tool-shader action flags `[invert, flatten]` for one brush mode.
pub(super) fn sculpt_cursor_action(mode: BrushMode) -> [f32; 2] {
    match mode {
        BrushMode::Add => [0.0, 0.0],
        BrushMode::Remove => [1.0, 0.0],
        BrushMode::Relax | BrushMode::Smooth => [0.0, 1.0],
    }
}
