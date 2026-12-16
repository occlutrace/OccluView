//! Tests for camera panning.

use glam::{Vec2, Vec3};

use super::*;

#[test]
fn pan_screen_moves_target_in_view_plane() {
    let mut camera = Camera {
        target: Vec3::ZERO,
        distance: 100.0,
        yaw: 0.0,
        pitch: 0.0,
        fovy: 60.0_f32.to_radians(),
        projection: CameraProjection::Orthographic,
        ..Camera::default()
    };

    camera.pan_screen(Vec2::new(40.0, 0.0), Vec2::new(400.0, 400.0));

    assert!(camera.target.x < 0.0, "target={}", camera.target);
    assert!(camera.target.y.abs() < 1e-6, "target={}", camera.target);
    assert!(camera.target.z.abs() < 1e-6, "target={}", camera.target);
}

#[test]
fn orthographic_pan_uses_view_height_not_camera_distance() {
    let mut camera = Camera {
        target: Vec3::ZERO,
        distance: 1000.0,
        yaw: 0.0,
        pitch: 0.0,
        orthographic_height: 40.0,
        projection: CameraProjection::Orthographic,
        ..Camera::default()
    };

    camera.pan_screen(Vec2::new(40.0, 0.0), Vec2::new(400.0, 400.0));

    assert!(
        (camera.target.x + 4.0).abs() < 1e-5,
        "target={}",
        camera.target
    );
    assert!(camera.target.y.abs() < 1e-6, "target={}", camera.target);
    assert!(camera.target.z.abs() < 1e-6, "target={}", camera.target);
}

#[test]
fn pan_screen_works_near_vertical_orbit() {
    let mut camera = Camera {
        target: Vec3::ZERO,
        distance: 100.0,
        yaw: 0.0,
        pitch: core::f32::consts::FRAC_PI_2,
        fovy: 60.0_f32.to_radians(),
        ..Camera::default()
    };

    camera.pan_screen(Vec2::new(0.0, 40.0), Vec2::new(400.0, 400.0));

    assert!(camera.target.is_finite(), "target={}", camera.target);
    assert!(camera.target.length() > 0.1, "target={}", camera.target);
}

#[test]
fn pan_screen_ignores_a_non_positive_viewport_height() {
    let mut camera = Camera::default();
    let target = camera.target;

    camera.pan_screen(Vec2::new(40.0, 20.0), Vec2::new(400.0, 0.0));
    assert_eq!(camera.target, target);

    camera.pan_screen(Vec2::new(40.0, 20.0), Vec2::new(400.0, -600.0));
    assert_eq!(camera.target, target);
}

#[test]
fn panning_the_view_center_does_not_replace_the_orbit_pivot() {
    let mut camera = Camera::default();
    let pivot = camera.orbit_pivot;

    camera.pan_screen(Vec2::new(80.0, -40.0), Vec2::new(800.0, 600.0));

    assert_eq!(camera.orbit_pivot, pivot);
    assert_ne!(camera.target, pivot);
}

#[test]
fn pan_screen_ignores_a_delta_that_overflows_the_target() {
    let mut camera = Camera::default();
    let target = camera.target;

    camera.pan_screen(Vec2::new(f32::MAX, 0.0), Vec2::new(400.0, 1.0));

    assert_eq!(camera.target, target);
}

#[test]
fn pan_screen_ignores_a_non_finite_view_height() {
    let mut camera = Camera::default();
    let target_before = camera.target;
    camera.orthographic_height = f32::NAN;
    camera.pan_screen(Vec2::new(25.0, -12.0), Vec2::new(800.0, 600.0));
    assert_eq!(camera.target, target_before);
}

#[test]
fn pan_screen_ignores_non_finite_delta_or_viewport() {
    let mut camera = Camera::default();
    let target = camera.target;

    camera.pan_screen(Vec2::new(f32::NAN, 40.0), Vec2::new(400.0, 400.0));
    camera.pan_screen(Vec2::new(40.0, 0.0), Vec2::new(f32::INFINITY, 400.0));

    assert_eq!(camera.target, target);
}
