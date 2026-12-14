//! Pointer and wheel input mapped to camera orbit and zoom.

use glam::Vec2;

/// Orbit radians per viewport radius.
const CAD_ORBIT_DRAG_GAIN: f32 = 3.0;

/// Natural-log zoom per scroll point.
const CAD_ZOOM_SCROLL_SENSITIVITY: f32 = 0.0024;

/// Multiplicative zoom factor for a wheel scroll in points; below 1 zooms in.
/// Scroll magnitudes at or below `f32::EPSILON` and non-finite values return 1.0.
pub fn zoom_factor_from_scroll(scroll_y: f32) -> f32 {
    if !scroll_y.is_finite() || scroll_y.abs() <= f32::EPSILON {
        return 1.0;
    }
    (-scroll_y * CAD_ZOOM_SCROLL_SENSITIVITY).exp()
}

/// View-relative orbit in radians from a pointer delta; `None` for non-finite
/// input, a viewport radius at or below `f32::EPSILON`, or a near-zero delta.
/// The radius is half the smaller viewport dimension. The x component is
/// negated, so a rightward drag returns a negative yaw delta.
pub fn orbit_delta_from_pointer_motion(delta_px: Vec2, viewport_size_px: Vec2) -> Option<Vec2> {
    if !delta_px.is_finite() || !viewport_size_px.is_finite() {
        return None;
    }
    let radius = viewport_size_px.x.min(viewport_size_px.y) * 0.5;
    if radius <= f32::EPSILON {
        return None;
    }

    let scaled = Vec2::new(delta_px.x / radius, delta_px.y / radius) * CAD_ORBIT_DRAG_GAIN;
    (scaled.length_squared() > f32::EPSILON).then_some(Vec2::new(-scaled.x, scaled.y))
}
