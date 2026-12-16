//! Camera framing and matrix helpers for the viewer.

use glam::{Mat4, Vec3};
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

/// World-to-view matrix for `cam`.
pub fn build_view_matrix(cam: &Camera) -> Mat4 {
    occluview_render::camera_view_matrix(cam)
}

/// Orthographic view-to-clip matrix for `cam` at `aspect` (width / height).
pub fn build_proj_matrix(cam: &Camera, aspect: f32) -> Mat4 {
    occluview_render::camera_ortho_proj_matrix(cam, aspect)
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
        build_view_matrix(cam),
        build_proj_matrix(cam, aspect),
        camera_studio_light_dir(cam),
        cam.eye(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_matrix_is_orthographic_and_ignores_fovy() {
        let camera = Camera {
            orthographic_height: 120.0,
            near: 0.25,
            far: 2000.0,
            fovy: 20.0_f32.to_radians(),
            ..Camera::default()
        };
        let mut changed_fovy = camera;
        changed_fovy.fovy = 80.0_f32.to_radians();

        let baseline = build_proj_matrix(&camera, 1.5).to_cols_array();
        let changed = build_proj_matrix(&changed_fovy, 1.5).to_cols_array();
        assert!(
            baseline
                .into_iter()
                .zip(changed)
                .all(|(left, right)| (left - right).abs() <= f32::EPSILON),
            "orthographic projection should not depend on fovy"
        );
    }

    #[test]
    fn studio_light_tracks_camera_basis() {
        let camera = Camera::default();
        let dir = camera_studio_light_dir(&camera);

        assert!(dir.is_finite());
        assert!((dir.length() - 1.0).abs() < 1e-5, "dir={dir}");
        let turned = Camera { yaw: 1.1, ..camera };
        let turned_dir = camera_studio_light_dir(&turned);
        assert!(turned_dir.is_finite());
        assert!((turned_dir.length() - 1.0).abs() < 1e-5, "dir={turned_dir}");
        assert!(turned_dir.dot(-turned.view_direction()) > 0.0);
        assert!(
            (turned_dir - dir).length() > 1e-3,
            "a yawed camera must rotate the light direction: base={dir} turned={turned_dir}"
        );
    }
}
