//! Camera defaults, occlusal framing and clip-plane fitting.

use glam::Vec3;

use crate::bbox::Aabb;

use super::{BBOX_FRAME_FILL, Camera, CameraProjection, MIN_ORTHOGRAPHIC_HEIGHT_MM};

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
    /// Refit the near and far planes around `bbox`; an invalid box or view leaves them unchanged.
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

    /// Frame `bbox` in the occlusal orientation with `target` and `orbit_pivot` at its center;
    /// invalid input changes nothing and returns `false`.
    pub fn fit_occlusal(&mut self, bbox: Aabb, fovy: f32) -> bool {
        if bbox.is_empty()
            || !bbox.min.is_finite()
            || !bbox.max.is_finite()
            || !fovy.is_finite()
            || !(0.0..core::f32::consts::PI).contains(&fovy)
        {
            return false;
        }
        let center = bbox.center();
        let size = bbox.size();
        let planar_half = 0.5_f32 * size.x.max(size.z);
        let vertical_half = 0.5_f32 * size.y;
        let radius = planar_half.hypot(vertical_half).max(1.0);

        let before = *self;

        self.focus_on(center);
        self.set_yaw_pitch(0.0, OCCLUSAL_ELEVATION_RADIANS);
        if fit_orthographic_view(self, bbox, radius, fovy) {
            true
        } else {
            *self = before;
            false
        }
    }

    /// Frame `bbox` in the occlusal orientation with `target` and `orbit_pivot` at its center;
    /// invalid input changes nothing.
    #[must_use]
    pub fn frame_occlusal(mut self, bbox: Aabb, fovy: f32) -> Self {
        self.fit_occlusal(bbox, fovy);
        self
    }
}

pub(super) fn fit_orthographic_view(
    camera: &mut Camera,
    bbox: Aabb,
    radius: f32,
    fovy: f32,
) -> bool {
    let orthographic_height = (radius * 2.0 / BBOX_FRAME_FILL).max(MIN_ORTHOGRAPHIC_HEIGHT_MM);
    let half_fov = 0.5 * fovy;
    let distance = if half_fov > 1e-5 {
        radius / half_fov.tan() / BBOX_FRAME_FILL
    } else {
        radius * 2.0
    };
    if !orthographic_height.is_finite() || !distance.is_finite() {
        return false;
    }
    camera.projection = CameraProjection::Orthographic;
    camera.fovy = fovy;
    camera.orthographic_height = orthographic_height;
    camera.distance = distance;
    camera.fit_clip_planes_to_bbox(bbox);
    true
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
