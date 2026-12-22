//! Orthographic view rays for pointer positions in a viewport.

use glam::{Vec2, Vec3};

use crate::Aabb;

use super::Camera;

impl Camera {
    /// Orthographic view ray through `pointer_px` in a `viewport_px` viewport; the origin is on
    /// the eye plane and `None` covers non-finite or degenerate input. Pointer coordinates are
    /// relative to the viewport's top-left corner with Y down.
    #[must_use]
    pub fn viewport_ray(&self, pointer_px: Vec2, viewport_px: Vec2) -> Option<(Vec3, Vec3)> {
        let width = viewport_px.x;
        let height = viewport_px.y;
        if !viewport_px.is_finite() || width <= 0.0 || height <= 0.0 || !pointer_px.is_finite() {
            return None;
        }
        let eye = self.eye();
        if !eye.is_finite() {
            return None;
        }
        let (right, up, forward) = self.view_basis()?;
        let half_height = self.orthographic_height * 0.5;
        let half_width = half_height * (width / height);
        if !half_height.is_finite()
            || !half_width.is_finite()
            || half_height <= f32::EPSILON
            || half_width <= f32::EPSILON
        {
            return None;
        }
        let x = (pointer_px.x / width) * 2.0 - 1.0;
        let y = 1.0 - (pointer_px.y / height) * 2.0;
        let origin = eye + right * x * half_width + up * y * half_height;
        origin.is_finite().then_some((origin, forward))
    }

    /// Orthographic view ray for picking in `bbox`: the origin sits on the near plane fitted to
    /// `bbox`, so geometry the projection renders behind the eye stays pickable.
    #[must_use]
    pub fn viewport_ray_for_bbox(
        &self,
        pointer_px: Vec2,
        viewport_px: Vec2,
        bbox: Aabb,
    ) -> Option<(Vec3, Vec3)> {
        let (origin, direction) = self.viewport_ray(pointer_px, viewport_px)?;
        let mut fitted = *self;
        fitted.fit_clip_planes_to_bbox(bbox);
        let origin = origin + direction * fitted.near;
        origin.is_finite().then_some((origin, direction))
    }
}
