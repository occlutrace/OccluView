//! Viewport picking, orbit and pan input helpers and the orthographic projector.

use eframe::egui;
use glam::{Vec2, Vec3};
use occluview_core::{Camera, Scene, SceneMeshId, ScenePickHit, orbit_delta_from_pointer_motion};

/// Orbit delta for pointer motion over a viewport; `None` when degenerate.
pub fn orbit_delta_from_drag(delta_px: egui::Vec2, viewport_size: egui::Vec2) -> Option<Vec2> {
    orbit_delta_from_pointer_motion(
        Vec2::new(delta_px.x, delta_px.y),
        Vec2::new(viewport_size.x, viewport_size.y),
    )
}

/// Whether middle-button drag or held primary and secondary buttons pan the viewport.
pub fn viewport_pan_drag_active(ctx: &egui::Context, response: &egui::Response) -> bool {
    let primary_secondary_down = ctx.input(|i| {
        i.pointer.button_down(egui::PointerButton::Primary)
            && i.pointer.button_down(egui::PointerButton::Secondary)
    });
    response.dragged_by(egui::PointerButton::Middle)
        || viewport_combined_pan_drag_active(
            primary_secondary_down,
            response.is_pointer_button_down_on(),
        )
}

fn viewport_combined_pan_drag_active(
    primary_secondary_down: bool,
    viewport_press_owned: bool,
) -> bool {
    primary_secondary_down && viewport_press_owned
}

/// Whether secondary-button drag orbits the view rather than panning.
pub fn viewport_orbit_drag_active(
    pan_drag_active: bool,
    secondary_down: bool,
    orbit_cursor_grabbed: bool,
    secondary_owned_motion: Option<egui::Vec2>,
) -> bool {
    !pan_drag_active
        && secondary_down
        && (orbit_cursor_grabbed
            || secondary_owned_motion.is_some_and(|motion| motion.length_sq() > f32::EPSILON))
}

/// Picked point under the pointer, or the scene bounds entry when no surface is hit.
pub fn pick_scene_point(
    camera: &Camera,
    viewport_rect: egui::Rect,
    pointer: egui::Pos2,
    scene: &Scene,
) -> Option<Vec3> {
    let (origin, direction) = viewport_ray_for_scene(camera, viewport_rect, pointer, scene)?;
    scene
        .pick_ray_hit(origin, direction)
        .map(|hit| hit.point)
        .or_else(|| scene.bbox().ray_entry(origin, direction))
}

/// Nearest scene surface hit under the pointer.
pub fn pick_scene_hit(
    camera: &Camera,
    viewport_rect: egui::Rect,
    pointer: egui::Pos2,
    scene: &Scene,
) -> Option<ScenePickHit> {
    let (origin, direction) = viewport_ray_for_scene(camera, viewport_rect, pointer, scene)?;
    scene.pick_ray_hit(origin, direction)
}

/// Picks the first surface on `layer`, ignoring other layers. In an alignment
/// overlap the nearest surface is often the other scan.
pub fn pick_layer_hit(
    camera: &Camera,
    viewport_rect: egui::Rect,
    pointer: egui::Pos2,
    scene: &Scene,
    layer: SceneMeshId,
) -> Option<ScenePickHit> {
    let (origin, direction) = viewport_ray_for_scene(camera, viewport_rect, pointer, scene)?;
    scene.pick_layer_ray_hit(origin, direction, layer)
}

/// Orthographic camera projector mapping world points to viewport points.
pub struct OrthoProjector {
    eye: Vec3,
    forward: Vec3,
    right: Vec3,
    up: Vec3,
    half_width: f32,
    half_height: f32,
    width: f32,
    height: f32,
    left: f32,
    top: f32,
}

impl OrthoProjector {
    /// `None` when the camera or viewport is non-finite or degenerate.
    pub fn new(camera: &Camera, viewport: egui::Rect) -> Option<Self> {
        let width = viewport.width();
        let height = viewport.height();
        if !viewport.is_finite()
            || !width.is_finite()
            || !height.is_finite()
            || width <= 0.0
            || height <= 0.0
        {
            return None;
        }
        let eye = camera.eye();
        if !eye.is_finite() {
            return None;
        }
        let (right, up, forward) = super::camera::view_basis(camera)?;
        let half_height = camera.orthographic_height * 0.5;
        let half_width = half_height * (width / height);
        if !half_height.is_finite()
            || !half_width.is_finite()
            || half_height <= f32::EPSILON
            || half_width <= f32::EPSILON
        {
            return None;
        }
        Some(Self {
            eye,
            forward,
            right,
            up,
            half_width,
            half_height,
            width,
            height,
            left: viewport.left(),
            top: viewport.top(),
        })
    }

    /// World point to viewport point and depth; `None` if non-finite.
    #[inline]
    pub fn project(&self, point: Vec3) -> Option<(egui::Pos2, f32)> {
        if !point.is_finite() {
            return None;
        }
        let offset = point - self.eye;
        let depth = offset.dot(self.forward);
        if !depth.is_finite() {
            return None;
        }
        let ndc_x = offset.dot(self.right) / self.half_width;
        let ndc_y = offset.dot(self.up) / self.half_height;
        #[allow(
            clippy::manual_midpoint,
            reason = "preserve established last-bit screen geometry"
        )]
        let screen = egui::pos2(
            self.left + (ndc_x + 1.0) * 0.5 * self.width,
            self.top + (1.0 - (ndc_y + 1.0) * 0.5) * self.height,
        );
        screen.is_finite().then_some((screen, depth))
    }

    /// Camera direction pointing from the scene toward the viewer.
    #[inline]
    pub fn toward_viewer(&self) -> Vec3 {
        -self.forward
    }
}

/// Project a world point to viewport coordinates and depth.
pub fn project_world_to_viewport(
    camera: &Camera,
    viewport_rect: egui::Rect,
    point: Vec3,
) -> Option<(egui::Pos2, f32)> {
    OrthoProjector::new(camera, viewport_rect)?.project(point)
}

fn viewport_ray_for_scene(
    camera: &Camera,
    viewport_rect: egui::Rect,
    pointer: egui::Pos2,
    scene: &Scene,
) -> Option<(Vec3, Vec3)> {
    let bbox = scene.bbox();
    if bbox.is_empty() || !viewport_rect.contains(pointer) {
        return None;
    }
    let (origin, direction) = viewport_ray(camera, viewport_rect, pointer)?;
    let mut fitted_camera = *camera;
    fitted_camera.fit_clip_planes_to_bbox(bbox);
    // Orthographic rendering includes the fitted depth range behind the eye.
    let origin = origin + direction * fitted_camera.near;
    origin.is_finite().then_some((origin, direction))
}

/// World ray under the pointer along the camera forward axis.
pub fn viewport_ray(
    camera: &Camera,
    viewport_rect: egui::Rect,
    pointer: egui::Pos2,
) -> Option<(Vec3, Vec3)> {
    if !viewport_rect.is_finite() || !pointer.x.is_finite() || !pointer.y.is_finite() {
        return None;
    }
    let projector = OrthoProjector::new(camera, viewport_rect)?;
    let x = ((pointer.x - projector.left) / projector.width) * 2.0 - 1.0;
    let y = 1.0 - ((pointer.y - projector.top) / projector.height) * 2.0;
    let origin = projector.eye
        + projector.right * x * projector.half_width
        + projector.up * y * projector.half_height;
    origin.is_finite().then_some((origin, projector.forward))
}

#[cfg(test)]
mod tests;
