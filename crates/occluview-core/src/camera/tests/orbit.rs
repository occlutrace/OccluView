//! Tests for camera orbit gestures and angle handling.

use glam::{Quat, Vec2, Vec3};

use super::*;

#[test]
fn eye_orbits_target() {
    let c = Camera {
        target: Vec3::ZERO,
        distance: 10.0,
        yaw: 0.0,
        pitch: 0.0,
        ..Camera::default()
    };
    let eye = c.eye();
    assert!(
        (eye - Vec3::new(0.0, 0.0, 10.0)).length() < 1e-4,
        "eye={eye}"
    );
}

#[test]
fn orbit_by_preserves_distance_and_allows_pitch_past_vertical() {
    let mut camera = Camera {
        distance: 120.0,
        pitch: 1.2,
        ..Camera::default()
    };

    camera.orbit_by(0.5, 0.5);

    assert_eq!(camera.distance, 120.0);
    assert!((camera.yaw - 0.5).abs() < 1e-6, "yaw={}", camera.yaw);
    assert!(
        camera.pitch > core::f32::consts::FRAC_PI_2,
        "pitch={}",
        camera.pitch
    );
}

#[test]
fn orbit_by_wraps_large_pitch_to_stable_range() {
    let mut camera = Camera {
        pitch: 0.0,
        ..Camera::default()
    };

    camera.orbit_by(0.0, core::f32::consts::TAU * 2.0 + 0.25);

    assert!(camera.pitch.abs() < 0.5, "pitch={}", camera.pitch);
}

#[test]
fn orbit_by_wraps_finite_deltas_whose_sum_overflows() {
    let mut camera = Camera {
        yaw: 3.0e38,
        pitch: -3.0e38,
        ..Camera::default()
    };

    camera.orbit_by(3.0e38, -3.0e38);

    assert!(camera.yaw.is_finite(), "yaw={}", camera.yaw);
    assert!(camera.pitch.is_finite(), "pitch={}", camera.pitch);
    assert!(camera.resolved_orientation().is_finite());
}

#[test]
fn view_relative_orbit_keeps_horizontal_drag_active_from_vertical_view() {
    let mut camera = Camera {
        distance: 100.0,
        yaw: 0.0,
        pitch: core::f32::consts::FRAC_PI_2,
        ..Camera::default()
    };
    let before = camera.eye();

    camera.orbit_view_by(0.35, 0.0);

    let after = camera.eye();
    assert!(after.is_finite(), "eye={after}");
    assert!(
        (after - before).length() > 1.0,
        "horizontal view-relative orbit should not stall at vertical pitch: before={before} after={after}"
    );
    assert!((after.distance(camera.target) - 100.0).abs() < 1e-3);
}

#[test]
fn view_relative_orbit_vertical_drag_uses_current_screen_right_axis() {
    let mut camera = Camera {
        distance: 100.0,
        yaw: core::f32::consts::FRAC_PI_2,
        pitch: 0.0,
        ..Camera::default()
    };
    let before = camera.eye();

    camera.orbit_view_by(0.0, 0.30);

    let after = camera.eye();
    assert!(after.y > before.y + 1.0, "before={before} after={after}");
    assert!((after.distance(camera.target) - 100.0).abs() < 1e-3);
}

#[test]
fn view_relative_orbit_crosses_vertical_without_bouncing() {
    let mut camera = Camera {
        distance: 100.0,
        yaw: 0.25,
        pitch: core::f32::consts::FRAC_PI_2 - 0.04,
        ..Camera::default()
    };
    let before = camera.eye();

    camera.orbit_view_by(0.0, 0.18);
    let after = camera.eye();
    camera.orbit_view_by(0.0, 0.18);
    let after_second = camera.eye();

    let first_step = after - before;
    let second_step = after_second - after;

    assert!(camera.orientation.is_some());
    assert!(after.is_finite(), "after={after}");
    assert!(after_second.is_finite(), "after_second={after_second}");
    assert!(
        first_step.length() > 1.0 && second_step.length() > 1.0,
        "orbit should keep moving smoothly: first={first_step}, second={second_step}"
    );
    assert!(
        first_step.normalize().dot(second_step.normalize()) > 0.65,
        "orbit step reversed while crossing vertical: first={first_step}, second={second_step}"
    );
    assert!((camera.eye().distance(camera.target) - 100.0).abs() < 1e-3);
}

#[test]
fn trackball_orbit_has_no_vertical_scroll_limit_or_snap() {
    let mut camera = Camera {
        distance: 100.0,
        yaw: 0.15,
        pitch: core::f32::consts::FRAC_PI_2 - 0.06,
        ..Camera::default()
    };
    let mut previous_eye = camera.eye();
    let mut previous_step: Option<Vec3> = None;

    for step in 0..14 {
        let y0 = -0.72 + step as f32 * 0.12;
        let y1 = y0 + 0.12;
        camera.orbit_trackball(Vec2::new(0.08, y0), Vec2::new(0.08, y1));
        let eye = camera.eye();
        let motion = eye - previous_eye;

        assert!(eye.is_finite(), "step={step} eye={eye}");
        assert!(
            motion.length() > 0.20,
            "trackball orbit stalled while crossing vertical: step={step} motion={motion}"
        );
        if let Some(prev) = previous_step {
            assert!(
                prev.normalize().dot(motion.normalize()) > 0.20,
                "trackball orbit snapped/reversed: step={step} prev={prev} motion={motion}"
            );
        }
        assert!((eye.distance(camera.target) - 100.0).abs() < 1e-3);
        previous_step = Some(motion);
        previous_eye = eye;
    }
}

#[test]
fn trackball_orbit_dragging_down_moves_camera_down_from_front_view() {
    let mut camera = Camera {
        distance: 100.0,
        yaw: 0.0,
        pitch: 0.0,
        ..Camera::default()
    };
    let before = camera.eye();

    camera.orbit_trackball(Vec2::new(0.0, 0.0), Vec2::new(0.0, -0.35));
    let after = camera.eye();

    assert!(after.y < before.y - 1.0, "before={before} after={after}");
    assert!((after.distance(camera.target) - 100.0).abs() < 1e-3);
}

#[test]
fn trackball_orbit_dragging_right_moves_camera_right_from_front_view() {
    let mut camera = Camera {
        distance: 100.0,
        yaw: 0.0,
        pitch: 0.0,
        ..Camera::default()
    };
    let before = camera.eye();

    camera.orbit_trackball(Vec2::new(0.0, 0.0), Vec2::new(0.35, 0.0));
    let after = camera.eye();

    assert!(after.x > before.x + 1.0, "before={before} after={after}");
    assert!((after.distance(camera.target) - 100.0).abs() < 1e-3);
}

#[test]
fn trackball_orbit_keeps_moving_during_large_repeated_drags() {
    let mut camera = Camera {
        distance: 100.0,
        yaw: 0.0,
        pitch: 0.0,
        ..Camera::default()
    };
    let mut previous_eye = camera.eye();

    for step in 0..24 {
        camera.orbit_trackball(Vec2::new(-0.95, 0.0), Vec2::new(0.95, 0.0));
        let eye = camera.eye();
        let motion = eye - previous_eye;

        assert!(eye.is_finite(), "step={step} eye={eye}");
        assert!(
            motion.length() > 0.05,
            "large repeated orbit should not hit a virtual mouse wall: step={step} motion={motion}"
        );
        assert!((eye.distance(camera.target) - 100.0).abs() < 1e-3);
        previous_eye = eye;
    }
}

#[test]
fn orbit_by_ignores_non_finite_and_zero_deltas() {
    let mut camera = Camera {
        target: Vec3::new(10.0, 0.0, 0.0),
        orbit_pivot: Vec3::ZERO,
        distance: 100.0,
        ..Camera::default()
    };
    camera.orientation = Some(
        (Quat::from_rotation_y(0.3) * Quat::from_rotation_x(-0.2) * Quat::from_rotation_z(0.4))
            .normalize(),
    );
    let orientation_before = camera.orientation;
    let target_before = camera.target;

    camera.orbit_by(f32::NAN, f32::NAN);
    assert_eq!(camera.orientation, orientation_before);
    assert_eq!(camera.target, target_before);

    camera.orbit_by(0.0, 0.0);
    assert_eq!(camera.orientation, orientation_before);
    assert_eq!(camera.target, target_before);
}

#[test]
fn orbit_by_ignores_a_non_finite_yaw_delta_and_applies_the_pitch_delta() {
    let mut camera = Camera {
        distance: 100.0,
        yaw: 0.4,
        pitch: 0.2,
        ..Camera::default()
    };

    camera.orbit_by(f32::NAN, 0.25);

    assert_eq!(camera.yaw, 0.4);
    assert!((camera.pitch - 0.45).abs() < 1e-6, "pitch={}", camera.pitch);
}

#[test]
fn orbit_view_and_trackball_ignore_non_finite_input() {
    let mut camera = Camera {
        distance: 100.0,
        ..Camera::default()
    };
    let before = camera;

    camera.orbit_view_by(f32::NAN, 0.1);
    camera.orbit_view_by(0.1, f32::INFINITY);
    camera.orbit_trackball(Vec2::new(f32::NAN, 0.0), Vec2::ZERO);
    camera.orbit_trackball(Vec2::ZERO, Vec2::new(0.0, f32::NEG_INFINITY));

    assert_eq!(camera, before);
}

#[test]
fn zero_view_orbit_and_trackball_motion_leave_the_camera_unchanged() {
    let mut camera = Camera {
        target: Vec3::new(10.0, 0.0, 0.0),
        distance: 100.0,
        ..Camera::default()
    };
    let before = camera;

    camera.orbit_view_by(0.0, 0.0);
    assert_eq!(camera, before);
    camera.orbit_trackball(Vec2::new(0.2, -0.3), Vec2::new(0.2, -0.3));
    assert_eq!(camera, before);
    camera.orbit_trackball(Vec2::new(2.0, 0.0), Vec2::new(3.0, 0.0));
    assert_eq!(camera, before);
}

#[test]
fn audit_core_049_1_orbit_by_after_crossing_vertical_keeps_the_view_upright() {
    let mut camera = Camera {
        distance: 100.0,
        yaw: 0.0,
        pitch: 1.0,
        ..Camera::default()
    };

    camera.orbit_view_by(0.0, 2.0);
    let up_before = camera.view_up();
    let derived = Camera {
        orientation: None,
        ..camera
    };
    assert!(
        (derived.view_up() - up_before).length() < 1e-3,
        "yaw/pitch must describe the orientation after crossing vertical: \
         yaw={} pitch={} up={up_before} derived={}",
        camera.yaw,
        camera.pitch,
        derived.view_up()
    );

    camera.orbit_by(0.0, 0.001);
    assert!(
        camera.view_up().dot(up_before) > 0.99,
        "a 0.001 rad pitch delta must not flip the view: up={}",
        camera.view_up()
    );
}
