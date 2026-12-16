use glam::Vec3;

use crate::Aabb;

use super::*;

#[test]
fn frame_occlusal_centers_on_bbox() {
    let c = Camera::default().frame_occlusal(cube_bbox(), 45.0_f32.to_radians());
    assert!((c.target - Vec3::ZERO).length() < 1e-4);
    assert!(c.distance > 10.0);
    assert_eq!(c.projection, CameraProjection::Orthographic);
    assert!(c.orthographic_height > 20.0);
}

#[test]
fn framing_resets_the_orbit_pivot_to_the_bbox_center() {
    let bbox = Aabb::from_min_max(Vec3::new(10.0, -4.0, 2.0), Vec3::new(34.0, 8.0, 18.0));
    let camera = Camera::default().frame_occlusal(bbox, 45.0_f32.to_radians());

    assert_eq!(camera.target, bbox.center());
    assert_eq!(camera.orbit_pivot, bbox.center());
}

#[test]
fn frame_occlusal_handles_empty_bbox() {
    let c = Camera::default().frame_occlusal(Aabb::EMPTY, 45.0_f32.to_radians());
    assert_eq!(c, Camera::default());
}

#[test]
fn default_camera_uses_orthographic_projection_for_mesh_inspection() {
    let camera = Camera::default();

    assert_eq!(camera.projection, CameraProjection::Orthographic);
    assert!(camera.orthographic_height > 0.0);
}

#[test]
fn frame_occlusal_ignores_a_non_finite_bbox() {
    let infinite = Aabb::from_min_max(Vec3::splat(f32::NEG_INFINITY), Vec3::splat(f32::INFINITY));
    let nan = Aabb::from_min_max(Vec3::splat(f32::NAN), Vec3::splat(f32::NAN));

    assert_eq!(
        Camera::default().frame_occlusal(infinite, 45.0_f32.to_radians()),
        Camera::default()
    );
    assert_eq!(
        Camera::default().frame_occlusal(nan, 45.0_f32.to_radians()),
        Camera::default()
    );
}

#[test]
fn frame_occlusal_rejects_a_non_finite_fovy() {
    let camera = Camera {
        target: Vec3::new(1.0, 2.0, 3.0),
        ..Camera::default()
    };
    let unchanged = camera;

    assert_eq!(camera.frame_occlusal(cube_bbox(), f32::NAN), unchanged);
    assert_eq!(
        camera.frame_occlusal(cube_bbox(), f32::NEG_INFINITY),
        unchanged
    );
}

#[test]
fn frame_occlusal_leaves_a_custom_camera_unchanged_when_the_bbox_radius_overflows() {
    let bbox = Aabb::from_min_max(Vec3::splat(-1.0e38), Vec3::splat(1.0e38));
    let camera = Camera {
        target: Vec3::new(1.0, 2.0, 3.0),
        ..Camera::default()
    };
    let unchanged = camera;

    let framed = camera.frame_occlusal(bbox, 45.0_f32.to_radians());

    assert_eq!(framed, unchanged);
}

#[test]
fn frame_occlusal_rejects_a_fovy_outside_the_supported_range() {
    let camera = Camera {
        target: Vec3::new(1.0, 2.0, 3.0),
        ..Camera::default()
    };
    let unchanged = camera;

    assert_eq!(camera.frame_occlusal(cube_bbox(), -0.1), unchanged);
    assert_eq!(
        camera.frame_occlusal(cube_bbox(), core::f32::consts::PI),
        unchanged
    );
    assert_eq!(
        camera.frame_occlusal(cube_bbox(), core::f32::consts::PI + 0.1),
        unchanged
    );
}
