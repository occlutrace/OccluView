//! Pointer and wheel input mapped to camera orbit and zoom.

use glam::Vec2;

/// Orbit radians per viewport radius.
const CAD_ORBIT_DRAG_GAIN: f32 = 3.0;

/// Natural-log zoom per scroll point.
const CAD_ZOOM_SCROLL_SENSITIVITY: f32 = 0.0024;

/// Multiplicative zoom factor for a scroll in points; below 1 zooms in; out-of-range returns 1.0.
pub fn zoom_factor_from_scroll(scroll_y: f32) -> f32 {
    if !scroll_y.is_finite() || scroll_y.abs() <= f32::EPSILON {
        return 1.0;
    }
    let factor = (-scroll_y * CAD_ZOOM_SCROLL_SENSITIVITY).exp();
    if factor.is_finite() && factor > 0.0 {
        factor
    } else {
        1.0
    }
}

/// View-relative orbit in radians from a pointer delta; `None` for degenerate or overflowing input.
pub fn orbit_delta_from_pointer_motion(delta_px: Vec2, viewport_size_px: Vec2) -> Option<Vec2> {
    if !delta_px.is_finite() || !viewport_size_px.is_finite() {
        return None;
    }
    let radius = viewport_size_px.x.min(viewport_size_px.y) * 0.5;
    if radius <= f32::EPSILON {
        return None;
    }

    let scaled = Vec2::new(delta_px.x / radius, delta_px.y / radius) * CAD_ORBIT_DRAG_GAIN;
    if !scaled.is_finite() {
        return None;
    }
    (scaled.length_squared() > f32::EPSILON).then_some(Vec2::new(-scaled.x, scaled.y))
}
