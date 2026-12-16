//! Preview scene pointer handling: orbit, pan, zoom, focus, and fit-view camera updates.

use glam::{Vec2, Vec3};
use occluview_core::{
    BBOX_FRAME_FILL, Camera, MIN_ORTHOGRAPHIC_HEIGHT_MM, orbit_delta_from_pointer_motion,
    zoom_factor_from_scroll,
};

use super::PreviewSceneState;

impl PreviewSceneState {
    pub(crate) fn orbit_drag_delta(&mut self, drag_delta_px: Vec2, viewport_px: [u16; 2]) -> bool {
        let viewport = Vec2::new(f32::from(viewport_px[0]), f32::from(viewport_px[1]));
        let Some(orbit_delta) = orbit_delta_from_pointer_motion(drag_delta_px, viewport) else {
            return false;
        };
        let before = self.camera;
        self.camera.orbit_view_by(orbit_delta.x, orbit_delta.y);
        self.camera != before
    }

    pub(crate) fn pan_drag(&mut self, drag_delta_px: Vec2, viewport_px: [u16; 2]) -> bool {
        let viewport = Vec2::new(f32::from(viewport_px[0]), f32::from(viewport_px[1]));
        if !drag_delta_px.is_finite()
            || drag_delta_px.length_squared() <= f32::EPSILON
            || viewport.x <= 0.0
            || viewport.y <= 0.0
        {
            return false;
        }
        let before = self.camera;
        self.camera.pan_screen(drag_delta_px, viewport);
        self.camera != before
    }

    pub(crate) fn zoom_scroll(&mut self, scroll_y: f32) -> bool {
        let scale = zoom_factor_from_scroll(scroll_y);
        if (scale - 1.0).abs() <= f32::EPSILON {
            return false;
        }
        let before = self.camera;
        self.camera.zoom_by(scale);
        self.camera != before
    }

    pub(crate) fn fit_view(&mut self) -> bool {
        let bbox = self.scene.bbox();
        if bbox.is_empty() || !bbox.min.is_finite() || !bbox.max.is_finite() {
            return false;
        }
        let radius = (0.5 * bbox.size().length()).max(1.0);
        let half_fov = 0.5 * self.camera.fovy;
        let orthographic_height = (radius * 2.0 / BBOX_FRAME_FILL).max(MIN_ORTHOGRAPHIC_HEIGHT_MM);
        let distance = if half_fov > 1e-5 {
            radius / half_fov.tan() / BBOX_FRAME_FILL
        } else {
            radius * 2.0
        };
        if !orthographic_height.is_finite() || !distance.is_finite() {
            return false;
        }
        self.camera.focus_on(bbox.center());
        self.camera.orthographic_height = orthographic_height;
        self.camera.distance = distance;
        self.camera.fit_clip_planes_to_bbox(bbox);
        true
    }

    pub(crate) fn focus_pointer(&mut self, pointer_px: Vec2, viewport_px: [u16; 2]) -> bool {
        let viewport = Vec2::new(f32::from(viewport_px[0]), f32::from(viewport_px[1]));
        let Some((origin, direction)) = viewport_ray(&self.camera, viewport, pointer_px) else {
            return false;
        };
        let bbox = self.scene.bbox();
        let Some(target) = self
            .scene
            .pick_ray(origin, direction)
            .or_else(|| bbox.ray_entry(origin, direction))
        else {
            return false;
        };
        let before = self.camera;
        self.camera.focus_on(target);
        self.camera != before
    }
}

fn viewport_ray(camera: &Camera, viewport_px: Vec2, pointer_px: Vec2) -> Option<(Vec3, Vec3)> {
    let width = viewport_px.x;
    let height = viewport_px.y;
    if width <= 0.0 || height <= 0.0 || !pointer_px.is_finite() {
        return None;
    }

    let x = (pointer_px.x / width) * 2.0 - 1.0;
    let y = 1.0 - (pointer_px.y / height) * 2.0;
    let eye = camera.eye();
    let forward = camera.view_direction();
    if forward.length_squared() <= f32::EPSILON {
        return None;
    }
    let up = camera.view_up();
    let right = forward.cross(up).normalize_or_zero();
    if right.length_squared() <= f32::EPSILON || up.length_squared() <= f32::EPSILON {
        return None;
    }

    let half_height = camera.orthographic_height * 0.5;
    let half_width = half_height * (width / height);
    let origin = eye + right * x * half_width + up * y * half_height;
    Some((origin, forward))
}

#[cfg(test)]
mod tests;
