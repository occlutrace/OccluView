use glam::Vec2;

/// Orbit radians per viewport radius, shared by the app viewport and the shell
/// preview.
///
/// Half the viewport's smaller dimension turns the model ~172°.
///
/// Retune only the magnitude; the drag direction is fixed by
/// `orbit_gain_scales_speed_without_flipping_direction`.
pub const CAD_ORBIT_DRAG_GAIN: f32 = 3.0;

/// Wheel sensitivity in e-folds per scroll point, shared by the app viewport
/// and the shell preview.
///
/// One 120-point wheel notch zooms about 1.33×.
///
/// Retune only the magnitude; the direction is fixed by
/// `zoom_direction_is_pinned_scroll_up_zooms_in`.
pub const CAD_ZOOM_SCROLL_SENSITIVITY: f32 = 0.0024;

/// Convert a wheel scroll (in points, + = scroll up) into a multiplicative
/// zoom factor for `Camera::zoom_by`: `< 1` shrinks the orthographic height
/// (zoom in), `> 1` grows it (zoom out).
pub fn zoom_factor_from_scroll(scroll_y: f32) -> f32 {
    if scroll_y.abs() <= f32::EPSILON {
        return 1.0;
    }
    (-scroll_y * CAD_ZOOM_SCROLL_SENSITIVITY).exp()
}

/// Convert raw pointer motion in viewport pixels into view-relative CAD orbit.
///
/// The input is a per-frame mouse delta, not an absolute cursor position. That
/// keeps rotation continuous even when the physical cursor reaches a window or
/// monitor edge.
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

    /// A rightward drag yields negative yaw and a downward drag positive pitch;
    /// flipping either inverts on-screen rotation.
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

        // Half the smaller viewport dimension must turn at least a half circle.
        let half_min =
            orbit_delta_from_pointer_motion(Vec2::new(300.0, 0.0), viewport).unwrap_or(Vec2::ZERO);
        assert!(
            half_min.x.abs() >= core::f32::consts::PI * 0.9,
            "orbit gain too low: {} rad for a half-viewport drag",
            half_min.x.abs()
        );
    }

    /// Scroll up zooms in and scroll down zooms out.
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

        // A 120-point notch closes at least 25% and stays under a 2x jump.
        let per_notch = 1.0 / zoom_factor_from_scroll(120.0);
        assert!(
            (1.25..2.0).contains(&per_notch),
            "per-notch zoom drifted out of the crisp band: {per_notch}"
        );
    }
}
