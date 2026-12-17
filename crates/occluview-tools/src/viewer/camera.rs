//! Camera framing and matrix helpers for the viewer.

use glam::Vec3;
use occluview_core::{Camera, Scene};
use occluview_render::GpuCamera;

/// Full vertical field of view for fitting the occlusal framing; the orthographic
/// projection ignores it.
const FRAME_FOV_RAD: f32 = 45.0_f32.to_radians();

/// Upward weight of the studio key light direction.
const STUDIO_LIGHT_UP_WEIGHT: f32 = 0.32;

/// Rightward weight of the studio key light direction.
const STUDIO_LIGHT_RIGHT_WEIGHT: f32 = 0.22;

/// Camera framed on the scene bounding box in the occlusal orientation; an
/// empty or non-finite box returns the default camera.
pub fn home_camera_for_scene(scene: &Scene) -> Camera {
    Camera::default().frame_occlusal(scene.bbox(), FRAME_FOV_RAD)
}

/// World-space direction toward the studio key light for `cam`.
fn camera_studio_light_dir(cam: &Camera) -> Vec3 {
    let forward = cam.view_direction();
    let up = cam.view_up();
    let right = forward.cross(up).normalize_or_zero();
    (-forward + up * STUDIO_LIGHT_UP_WEIGHT + right * STUDIO_LIGHT_RIGHT_WEIGHT).normalize_or_zero()
}

/// Unit camera basis `(right, up, forward)`; `None` when an axis is non-finite or degenerate.
pub(super) fn view_basis(camera: &Camera) -> Option<(Vec3, Vec3, Vec3)> {
    let forward = camera.view_direction();
    let up = camera.view_up();
    let right = forward.cross(up).normalize_or_zero();
    (forward.is_finite()
        && up.is_finite()
        && right.is_finite()
        && forward.length_squared() > f32::EPSILON
        && up.length_squared() > f32::EPSILON
        && right.length_squared() > f32::EPSILON)
        .then_some((right, up, forward))
}

/// GPU camera for `cam` at `aspect`, with the studio light direction.
pub fn gpu_camera(cam: &Camera, aspect: f32) -> GpuCamera {
    GpuCamera::new(
        occluview_render::camera_view_matrix(cam),
        occluview_render::camera_ortho_proj_matrix(cam, aspect),
        camera_studio_light_dir(cam),
        cam.eye(),
    )
}

#[cfg(test)]
mod tests;
