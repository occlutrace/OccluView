//! Color, height and action of the sculpt cursor per brush mode.

use eframe::egui;

use occluview_render::sculpt_tool_length;

use crate::sculpt::kernel::BrushMode;

/// Cursor height share for iron brushes relative to their radius.
const SCULPT_IRON_HEIGHT_SHARE: f32 = 0.22;

/// Cursor color for the Add brush.
const ADD_CURSOR_COLOR: egui::Color32 = egui::Color32::from_rgb(22, 136, 74);
/// Cursor color for the Remove brush.
const REMOVE_CURSOR_COLOR: egui::Color32 = egui::Color32::from_rgb(194, 58, 46);
/// Cursor color for the Relax brush.
const RELAX_CURSOR_COLOR: egui::Color32 = egui::Color32::from_rgb(43, 102, 177);
/// Cursor color for the Smooth brush.
const SMOOTH_CURSOR_COLOR: egui::Color32 = egui::Color32::from_rgb(60, 67, 72);
/// Number of RGBA channels in a cursor color.
const RGBA_CHANNELS: usize = 4;
/// Minimum brush radius in world millimeters.
const MIN_SCULPT_RADIUS_MM: f32 = 0.05;

pub(super) fn sculpt_cursor_color(mode: BrushMode) -> egui::Color32 {
    match mode {
        BrushMode::Add => ADD_CURSOR_COLOR,
        BrushMode::Remove => REMOVE_CURSOR_COLOR,
        BrushMode::Relax => RELAX_CURSOR_COLOR,
        BrushMode::Smooth => SMOOTH_CURSOR_COLOR,
    }
}

pub(super) fn sculpt_cursor_linear_rgba(color: egui::Color32) -> [f32; RGBA_CHANNELS] {
    /// Blend fraction toward white for the cursor color wash.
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

/// Tool height in world millimeters; Add and Remove floor the radius at 0.05 mm, Relax
/// and Smooth the height.
pub(super) fn sculpt_cursor_height(mode: BrushMode, strength: f32, radius: f32) -> f32 {
    if matches!(mode, BrushMode::Add | BrushMode::Remove) {
        sculpt_tool_length(strength) * radius.max(MIN_SCULPT_RADIUS_MM)
    } else {
        (radius * SCULPT_IRON_HEIGHT_SHARE).max(MIN_SCULPT_RADIUS_MM)
    }
}

pub(super) fn sculpt_cursor_action(mode: BrushMode) -> [f32; 2] {
    match mode {
        BrushMode::Add => [0.0, 0.0],
        BrushMode::Remove => [1.0, 0.0],
        BrushMode::Relax | BrushMode::Smooth => [0.0, 1.0],
    }
}
