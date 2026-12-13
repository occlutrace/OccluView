//! Pointer and wheel input mapped to camera orbit and zoom.

use glam::Vec2;

/// Orbit radians per viewport radius, shared with the shell preview.
pub const CAD_ORBIT_DRAG_GAIN: f32 = 3.0;

/// Natural-log zoom per scroll point, shared with the shell preview.
pub const CAD_ZOOM_SCROLL_SENSITIVITY: f32 = 0.0024;

/// Multiplicative zoom factor for a wheel scroll in points; below 1 zooms in.
/// Zero and non-finite scroll return 1.0.
pub fn zoom_factor_from_scroll(scroll_y: f32) -> f32 {
    if !scroll_y.is_finite() || scroll_y.abs() <= f32::EPSILON {
        return 1.0;
    }
    (-scroll_y * CAD_ZOOM_SCROLL_SENSITIVITY).exp()
}

/// View-relative orbit from a pointer delta; `None` for non-finite input, a
/// zero-radius viewport, or a near-zero delta.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orbit_gain_scales_speed_without_flipping_direction() {
        let viewport = Vec2::new(800.0, 600.0);
        let right = orbit_delta_from_pointer_motion(Vec2::new(120.0, 0.0), viewport);
        let down = orbit_delta_from_pointer_motion(Vec2::new(0.0, 120.0), viewport);
        assert!(right.is_some() && down.is_some(), "drags must map");
        let right = right.unwrap_or(Vec2::ZERO);
        let down = down.unwrap_or(Vec2::ZERO);

        assert!(right.x < 0.0, "rightward drag flipped: {right}");
        assert!(down.y > 0.0, "downward drag flipped: {down}");

        let half_min =
            orbit_delta_from_pointer_motion(Vec2::new(300.0, 0.0), viewport).unwrap_or(Vec2::ZERO);
        assert!(
            half_min.x.abs() >= core::f32::consts::PI * 0.9,
            "orbit gain too low: {} rad for a half-viewport drag",
            half_min.x.abs()
        );
    }

    #[test]
    fn zoom_direction_is_pinned_scroll_up_zooms_in() {
        assert!((zoom_factor_from_scroll(0.0) - 1.0).abs() < 1e-6);
        assert!(
            zoom_factor_from_scroll(120.0) < 1.0,
            "scroll up must zoom in"
        );
        assert!(
            zoom_factor_from_scroll(-120.0) > 1.0,
            "scroll down must zoom out"
        );

        let per_notch = 1.0 / zoom_factor_from_scroll(120.0);
        assert!(
            (1.25..2.0).contains(&per_notch),
            "per-notch zoom drifted out of the crisp band: {per_notch}"
        );
    }

    #[test]
    fn non_finite_scroll_is_no_zoom() {
        assert_eq!(zoom_factor_from_scroll(f32::NAN), 1.0);
        assert_eq!(zoom_factor_from_scroll(f32::INFINITY), 1.0);
        assert_eq!(zoom_factor_from_scroll(f32::NEG_INFINITY), 1.0);
    }
}
