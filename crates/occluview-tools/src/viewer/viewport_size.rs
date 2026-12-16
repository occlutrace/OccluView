//! Viewport render-target sizing, clamping, and hysteresis for rerender decisions.

use eframe::egui;

/// Default render target width and height in pixels.
pub const DEFAULT_RENDER_EXTENT_PX: [u16; 2] = [768, 512];

const MIN_RENDER_EXTENT_PX: u16 = 256;

const MAX_RENDER_EXTENT_PX: u16 = 2560;

/// Axis change that triggers a rerender; smaller changes are hysteresis.
const RENDER_SIZE_UPDATE_THRESHOLD_PX: u16 = 32;

/// Render target extent in pixels for a viewport in points and scale, clamped to the
/// supported bounds, or `None` for non-finite, non-positive or overflowing input.
pub fn desired_render_extent_px(
    viewport_points: egui::Vec2,
    pixels_per_point: f32,
) -> Option<[u16; 2]> {
    if !viewport_points.is_finite() || !pixels_per_point.is_finite() || pixels_per_point <= 0.0 {
        return None;
    }
    let width_px = viewport_points.x * pixels_per_point;
    let height_px = viewport_points.y * pixels_per_point;
    // A finite product can overflow to infinity, which would become a zero-size target.
    if !width_px.is_finite() || !height_px.is_finite() || width_px <= 0.0 || height_px <= 0.0 {
        return None;
    }
    Some(fitted_render_extent_px(width_px, height_px))
}

fn fitted_render_extent_px(width_px: f32, height_px: f32) -> [u16; 2] {
    let width = f64::from(width_px);
    let height = f64::from(height_px);
    let ceiling = f64::from(MAX_RENDER_EXTENT_PX);
    let floor = f64::from(MIN_RENDER_EXTENT_PX);
    let shrink = (ceiling / width).min(ceiling / height).min(1.0);
    let grow = (floor / width).max(floor / height).max(1.0);
    let scale = if grow > 1.0 { grow } else { shrink };
    [
        clamped_render_dimension_px(width * scale),
        clamped_render_dimension_px(height * scale),
    ]
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the rounded value is clamped to 256..=2560 before the cast"
)]
fn clamped_render_dimension_px(px: f64) -> u16 {
    px.round().clamp(
        f64::from(MIN_RENDER_EXTENT_PX),
        f64::from(MAX_RENDER_EXTENT_PX),
    ) as u16
}

/// True when either axis moved by at least the threshold.
pub fn render_extent_change_requires_rerender(current: [u16; 2], desired: [u16; 2]) -> bool {
    current[0].abs_diff(desired[0]) >= RENDER_SIZE_UPDATE_THRESHOLD_PX
        || current[1].abs_diff(desired[1]) >= RENDER_SIZE_UPDATE_THRESHOLD_PX
}

#[cfg(test)]
mod tests;
