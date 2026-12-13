use crate::bbox::Aabb;

use glam::Vec3;

use super::{Camera, CameraProjection, BBOX_FRAME_FILL, MIN_ORTHOGRAPHIC_HEIGHT_MM};

/// Camera elevation above the horizon for the occlusal fit, in radians (about
/// 34 degrees).
const OCCLUSAL_ELEVATION_RADIANS: f32 = 0.6;

impl Default for Camera {
    fn default() -> Self {
        Self {
            target: Vec3::ZERO,
            orbit_pivot: Vec3::ZERO,
            distance: 100.0,
            yaw: 0.0,
            // Looking down from above; the occlusal fit sets its own elevation.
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
    /// Refit near/far planes around a visible scene box for the current view.
    ///
    /// Orthographic depth is linear and uniform, so `near` may sit behind the
    /// eye. It is not clamped positive: with a wide scene seen from a close
    /// orbit the nearest corners fall behind the eye, and a positive clamp
    /// would hide every object nearer than it.
    pub fn fit_clip_planes_to_bbox(&mut self, bbox: Aabb) {
        if bbox.is_empty() {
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

        // Margin scales with the box (not an absolute distance); the 1 mm floor
        // only guards a degenerate zero-size box so near stays strictly < far.
        let bbox_radius = (bbox.size().length() * 0.5).max(1.0);
        let padding = (bbox_radius * 0.35).max(1.0);

        match self.projection {
            // Orthographic depth is linear, so `near` may be negative. A
            // perspective arm must clamp `near > 0` instead.
            CameraProjection::Orthographic => {
                self.near = min_depth - padding;
                self.far = (max_depth + padding).max(self.near + padding.max(10.0));
            }
        }
    }

    /// Frame a bounding box in the occlusal default orientation: the camera is
    /// raised by `OCCLUSAL_ELEVATION_RADIANS` above the horizontal rather than
    /// looking straight down Y.
    #[must_use]
    pub fn frame_occlusal(mut self, bbox: Aabb, fovy: f32) -> Self {
        if bbox.is_empty() {
            return self;
        }
        let center = bbox.center();
        let size = bbox.size();
        // Half-extent of the bbox in the occlusal (XZ) plane.
        let planar_half = 0.5_f32 * size.x.max(size.z);
        // Vertical half-extent. Keeps the arch depth in view too.
        let vertical_half = 0.5_f32 * size.y;
        let radius = planar_half.hypot(vertical_half).max(1.0);

        self.focus_on(center);
        self.set_yaw_pitch(0.0, OCCLUSAL_ELEVATION_RADIANS);
        self.projection = CameraProjection::Orthographic;
        self.fovy = fovy;
        self.orthographic_height = (radius * 2.0 / BBOX_FRAME_FILL).max(MIN_ORTHOGRAPHIC_HEIGHT_MM);
        // Fit so the bbox radius fills `BBOX_FRAME_FILL` of the half-height.
        let half_fov = 0.5 * fovy;
        self.distance = if half_fov > 1e-5 {
            radius / half_fov.tan() / BBOX_FRAME_FILL
        } else {
            radius * 2.0
        };
        self.fit_clip_planes_to_bbox(bbox);
        self
    }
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
