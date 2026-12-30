//! Color, height and action of the sculpt cursor per brush mode.

use eframe::egui;

use occluview_render::{SculptToolShape, sculpt_tool_length};

use crate::sculpt::kernel::BrushMode;
use crate::sculpt::tool::SculptTip;

/// Cursor height share for iron brushes relative to their radius.
const SCULPT_IRON_HEIGHT_SHARE: f32 = 0.22;
/// Smooth dome height share at zero strength.
const SCULPT_SMOOTH_HEIGHT_BASE: f32 = 0.12;
/// Smooth dome height gain with strength.
const SCULPT_SMOOTH_HEIGHT_GAIN: f32 = 0.65;

/// Cursor color for the Add brush.
const ADD_CURSOR_COLOR: egui::Color32 = egui::Color32::from_rgb(22, 136, 74);
/// Cursor color for the Remove brush.
const REMOVE_CURSOR_COLOR: egui::Color32 = egui::Color32::from_rgb(194, 58, 46);
/// Cursor color for the Relax brush.
const RELAX_CURSOR_COLOR: egui::Color32 = egui::Color32::from_rgb(43, 102, 177);
/// Cursor color for the Smooth brush; a teal that stays readable on pale enamel.
const SMOOTH_CURSOR_COLOR: egui::Color32 = egui::Color32::from_rgb(18, 137, 155);
/// Number of RGBA channels in a cursor color.
const RGBA_CHANNELS: usize = 4;
/// Minimum brush radius in world millimeters.
const MIN_SCULPT_RADIUS_MM: f32 = 0.05;

pub(super) struct SculptCursorLook {
    pub(super) shape: SculptToolShape,
    pub(super) color: egui::Color32,
    pub(super) action: [f32; 2],
    pub(super) smooth: f32,
}

pub(super) fn sculpt_cursor_look(mode: BrushMode, tip: SculptTip) -> SculptCursorLook {
    SculptCursorLook {
        shape: sculpt_cursor_shape(tip),
        color: sculpt_cursor_color(mode),
        action: sculpt_cursor_action(mode),
        smooth: sculpt_cursor_smooth(mode),
    }
}

pub(super) fn sculpt_cursor_shape(tip: SculptTip) -> SculptToolShape {
    match tip {
        SculptTip::Ball => SculptToolShape::Cone,
        SculptTip::Knife => SculptToolShape::Knife,
        SculptTip::Cylinder => SculptToolShape::Cylinder,
    }
}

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

/// Tool height in world millimeters; the Smooth dome scales with strength while
/// Relax keeps the flat iron height.
pub(super) fn sculpt_cursor_height(mode: BrushMode, strength: f32, radius: f32) -> f32 {
    let radius = radius.max(MIN_SCULPT_RADIUS_MM);
    match mode {
        BrushMode::Add | BrushMode::Remove => sculpt_tool_length(strength) * radius,
        BrushMode::Relax => (radius * SCULPT_IRON_HEIGHT_SHARE).max(MIN_SCULPT_RADIUS_MM),
        BrushMode::Smooth => {
            let strength = if strength.is_nan() {
                0.0
            } else {
                strength.clamp(0.0, 1.0)
            };
            (radius * (SCULPT_SMOOTH_HEIGHT_BASE + SCULPT_SMOOTH_HEIGHT_GAIN * strength))
                .max(MIN_SCULPT_RADIUS_MM)
        }
    }
}

pub(super) fn sculpt_cursor_action(mode: BrushMode) -> [f32; 2] {
    match mode {
        BrushMode::Add | BrushMode::Smooth => [0.0, 0.0],
        BrushMode::Remove => [1.0, 0.0],
        BrushMode::Relax => [0.0, 1.0],
    }
}

pub(super) fn sculpt_cursor_smooth(mode: BrushMode) -> f32 {
    match mode {
        BrushMode::Smooth => 1.0,
        BrushMode::Add | BrushMode::Remove | BrushMode::Relax => 0.0,
    }
}
