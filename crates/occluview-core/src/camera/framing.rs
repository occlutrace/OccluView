//! Camera defaults, clip-plane fitting and bounding-box framing.

use glam::Vec3;

use crate::bbox::Aabb;

use super::{Camera, CameraProjection, BBOX_FRAME_FILL, MIN_ORTHOGRAPHIC_HEIGHT_MM};

/// Eye elevation above the horizontal, in radians, for the occlusal preset.
const OCCLUSAL_ELEVATION_RADIANS: f32 = 0.6;

impl Default for Camera {
    fn default() -> Self {
        Self {
            target: Vec3::ZERO,
            orbit_pivot: Vec3::ZERO,
            distance: 100.0,
            yaw: 0.0,
            pitch: 1.0,
            orientation: None,
            projection: CameraProjection::Orthographic,
            orthographic_height: 100.0,
            fovy: 45.0_f32.to_radians(),
            near: 0.1,
            far: 10_000.0,
        }
    }
}

impl Camera {
    /// Refit the near and far planes around `bbox`; orthographic `near` may go
    /// below zero. Padding is 35% of the box radius, at least 1 mm, and the far
    /// plane stays at least 10 mm beyond the near plane. An empty or non-finite
    /// box, a degenerate or non-finite view, or a non-finite depth or near/far
    /// range leaves the planes unchanged.
    pub fn fit_clip_planes_to_bbox(&mut self, bbox: Aabb) {
        if bbox.is_empty() || !bbox.min.is_finite() || !bbox.max.is_finite() {
            return;
        }

        let eye = self.eye();
        let forward = self.view_direction();
        if !eye.is_finite() || forward.length_squared() <= f32::EPSILON {
            return;
        }

        let mut min_depth = f32::INFINITY;
        let mut max_depth = f32::NEG_INFINITY;
        for corner in bbox_corners(bbox) {
            let depth = (corner - eye).dot(forward);
            min_depth = min_depth.min(depth);
            max_depth = max_depth.max(depth);
        }

        if !min_depth.is_finite() || !max_depth.is_finite() {
            return;
        }

        let bbox_radius = (bbox.size().length() * 0.5).max(1.0);
        let padding = (bbox_radius * 0.35).max(1.0);

        let near = min_depth - padding;
        let far = (max_depth + padding).max(near + padding.max(10.0));
        if !near.is_finite() || !far.is_finite() {
            return;
        }

        match self.projection {
            CameraProjection::Orthographic => {
                self.near = near;
                self.far = far;
            }
        }
    }

    /// Frame `bbox` in the occlusal orientation, raised above the horizontal.
    /// Sets `target` and `orbit_pivot` to the box center. Returns `self` unchanged
    /// for an empty or non-finite box, or when the fitted view height or eye
    /// distance would not be finite.
    #[must_use]
    pub fn frame_occlusal(mut self, bbox: Aabb, fovy: f32) -> Self {
        if bbox.is_empty() || !bbox.min.is_finite() || !bbox.max.is_finite() {
            return self;
        }
        let center = bbox.center();
        let size = bbox.size();
        let planar_half = 0.5_f32 * size.x.max(size.z);
        let vertical_half = 0.5_f32 * size.y;
        let radius = planar_half.hypot(vertical_half).max(1.0);

        let before = self;

        self.focus_on(center);
        self.set_yaw_pitch(0.0, OCCLUSAL_ELEVATION_RADIANS);
        fit_orthographic_view(&mut self, bbox, radius, fovy);
        if self.orthographic_height.is_finite() && self.distance.is_finite() {
            self
        } else {
            before
        }
    }
}

/// Set the orthographic projection, field of view, view height, eye distance
/// and clip planes for a box with projected half-extent `radius`.
pub(super) fn fit_orthographic_view(camera: &mut Camera, bbox: Aabb, radius: f32, fovy: f32) {
    camera.projection = CameraProjection::Orthographic;
    camera.fovy = fovy;
    camera.orthographic_height = (radius * 2.0 / BBOX_FRAME_FILL).max(MIN_ORTHOGRAPHIC_HEIGHT_MM);
    let half_fov = 0.5 * fovy;
    camera.distance = if half_fov > 1e-5 {
        radius / half_fov.tan() / BBOX_FRAME_FILL
    } else {
        radius * 2.0
    };
    camera.fit_clip_planes_to_bbox(bbox);
}

fn bbox_corners(bbox: Aabb) -> [Vec3; 8] {
    let min = bbox.min;
    let max = bbox.max;
    [
        Vec3::new(min.x, min.y, min.z),
        Vec3::new(max.x, min.y, min.z),
        Vec3::new(min.x, max.y, min.z),
        Vec3::new(max.x, max.y, min.z),
        Vec3::new(min.x, min.y, max.z),
        Vec3::new(max.x, min.y, max.z),
        Vec3::new(min.x, max.y, max.z),
        Vec3::new(max.x, max.y, max.z),
    ]
}
