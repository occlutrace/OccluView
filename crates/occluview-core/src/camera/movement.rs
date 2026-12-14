//! Camera focus, zoom and pan.

use glam::{Vec2, Vec3};

use super::{Camera, MAX_ORTHOGRAPHIC_HEIGHT_MM, MIN_ORTHOGRAPHIC_HEIGHT_MM};

impl Camera {
    /// Move the orbit target and pivot to `point` in millimeters; non-finite points are ignored.
    pub fn focus_on(&mut self, point: Vec3) {
        if point.is_finite() {
            self.target = point;
            self.orbit_pivot = point;
        }
    }

    /// Scale the orthographic height, clamped to the limits; invalid factors are
    /// ignored and a non-finite result becomes the ceiling.
    pub fn zoom_by(&mut self, scale: f32) {
        if !scale.is_finite() || scale <= 0.0 {
            return;
        }
        let next = self.orthographic_height * scale;
        self.orthographic_height = if next.is_finite() {
            next.clamp(MIN_ORTHOGRAPHIC_HEIGHT_MM, MAX_ORTHOGRAPHIC_HEIGHT_MM)
        } else {
            MAX_ORTHOGRAPHIC_HEIGHT_MM
        };
    }

    /// Zoom around `pointer_px` in `viewport_px`, keeping that screen point fixed when the view basis
    /// and the updated target are finite; returns whether `orthographic_height` changed. Changes only
    /// `orthographic_height` and `target`; invalid input returns `false`.
    #[expect(
        clippy::float_cmp,
        reason = "exact stored orthographic_height identity, not a tolerance check"
    )]
    pub fn zoom_at_screen_point(
        &mut self,
        scale: f32,
        pointer_px: Vec2,
        viewport_px: Vec2,
    ) -> bool {
        if !scale.is_finite()
            || scale <= 0.0
            || !pointer_px.is_finite()
            || !viewport_px.is_finite()
            || viewport_px.x <= f32::EPSILON
            || viewport_px.y <= f32::EPSILON
        {
            return false;
        }

        let old_height = self.orthographic_height;
        let target_before = self.target;
        self.zoom_by(scale);
        let new_height = self.orthographic_height;
        if !old_height.is_finite()
            || !new_height.is_finite()
            || (new_height - old_height).abs() <= f32::EPSILON
        {
            return new_height != old_height;
        }

        let Some((right, up, _forward)) = self.view_basis() else {
            return new_height != old_height;
        };
        if !target_before.is_finite() {
            return new_height != old_height;
        }

        // +Y up to match the view-plane basis; the pointer comes in with Y down.
        let ndc = Vec2::new(
            pointer_px.x / viewport_px.x * 2.0 - 1.0,
            1.0 - pointer_px.y / viewport_px.y * 2.0,
        );
        let old_half_height = old_height * 0.5;
        let new_half_height = new_height * 0.5;
        let old_half_width = old_half_height * viewport_px.x / viewport_px.y;
        let new_half_width = new_half_height * viewport_px.x / viewport_px.y;
        let target_delta = right * (ndc.x * (old_half_width - new_half_width))
            + up * (ndc.y * (old_half_height - new_half_height));
        if target_delta.is_finite() {
            let next_target = self.target + target_delta;
            if next_target.is_finite() {
                self.target = next_target;
            }
        }

        new_height != old_height
    }

    /// Pan by a pixel delta with Y down; one pixel maps to `orthographic_height` divided by
    /// `viewport_px.y`, with `viewport_px.y` floored at one pixel. Moves `target` and leaves
    /// `orbit_pivot`; non-finite input, a non-positive viewport height, a non-finite height, a
    /// degenerate view basis or a non-finite result leave `target` unchanged.
    pub fn pan_screen(&mut self, delta_px: Vec2, viewport_px: Vec2) {
        if !delta_px.is_finite() || !viewport_px.is_finite() || viewport_px.y <= 0.0 {
            return;
        }

        let viewport_height = viewport_px.y.max(1.0);
        if !self.orthographic_height.is_finite() {
            return;
        }

        let Some((right, up, _forward)) = self.view_basis() else {
            return;
        };

        let world_per_pixel = self.orthographic_height / viewport_height;
        let next_x = self.target + (-delta_px.x * world_per_pixel) * right;
        let next = next_x + (delta_px.y * world_per_pixel) * up;
        if next.is_finite() {
            self.target = next;
        }
    }
}
