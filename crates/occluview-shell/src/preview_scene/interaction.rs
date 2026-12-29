//! Preview scene pointer handling: orbit, pan, zoom, focus, and fit-view camera updates.

use glam::Vec2;
use occluview_core::{orbit_delta_from_pointer_motion, zoom_factor_from_scroll};

use super::PreviewSceneState;

/// A focus move this short is rounding in the picked point: each focus moves the eye, so the same
/// pointer does not give back the same bits.
const FOCUS_NOISE_MM: f32 = 1e-3;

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
        let fovy = self.camera.fovy;
        self.camera.fit_occlusal(bbox, fovy)
    }

    pub(crate) fn focus_pointer(&mut self, pointer_px: Vec2, viewport_px: [u16; 2]) -> bool {
        let viewport = Vec2::new(f32::from(viewport_px[0]), f32::from(viewport_px[1]));
        let bbox = self.scene.bbox();
        let ray = self
            .camera
            .viewport_ray_for_bbox(pointer_px, viewport, bbox);
        let Some((origin, direction)) = ray else {
            return false;
        };
        let Some(target) = self
            .scene
            .pick_ray(origin, direction)
            .or_else(|| bbox.ray_entry(origin, direction))
        else {
            return false;
        };
        // Panning moves the target off the orbit pivot, so either one can call for the move.
        let moved = target
            .distance(self.camera.target)
            .max(target.distance(self.camera.orbit_pivot));
        if moved <= FOCUS_NOISE_MM {
            return false;
        }
        self.camera.focus_on(target);
        true
    }
}

#[cfg(test)]
mod tests;
