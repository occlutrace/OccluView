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
fn sustained_zoom_out_never_bricks_the_camera() {
    // A free-spinning wheel can deliver hundreds of notches in seconds.
    let mut camera = Camera::default();
    let out = zoom_factor_from_scroll(-120.0);
    for _ in 0..10_000 {
        camera.zoom_by(out);
    }
    assert!(
        camera.orthographic_height.is_finite(),
        "height must stay finite: {}",
        camera.orthographic_height
    );

    // Zooming back in must recover to a working magnification.
    let inward = zoom_factor_from_scroll(120.0);
    for _ in 0..10_000 {
        camera.zoom_by(inward);
    }
    assert!(
        camera.orthographic_height <= 1.0,
        "zoom-in must recover after a deep zoom-out: {}",
        camera.orthographic_height
    );

    // A camera that already carries a non-finite height heals on the next zoom.
    camera.orthographic_height = f32::INFINITY;
    camera.zoom_by(out);
    assert!(camera.orthographic_height.is_finite());

    // And a poisoned height must not leak into the target through a pan.
    camera.orthographic_height = f32::NAN;
    let target_before = camera.target;
    camera.pan_screen(Vec2::new(25.0, -12.0), Vec2::new(800.0, 600.0));
    assert_eq!(camera.target, target_before);
}

#[test]
fn pointer_motion_orbit_delta_is_relative_and_unbounded() {
    let viewport = Vec2::new(400.0, 200.0);
    let right = orbit_delta_from_pointer_motion(Vec2::new(100.0, 0.0), viewport);
    let down = orbit_delta_from_pointer_motion(Vec2::new(0.0, 50.0), viewport);
    let beyond_edge = orbit_delta_from_pointer_motion(Vec2::new(360.0, 0.0), viewport);

    assert!(right.is_some(), "right drag should map");
    assert!(down.is_some(), "down drag should map");
    assert!(
        beyond_edge.is_some(),
        "large relative drags should keep rotating"
    );

    let right = right.unwrap_or(Vec2::ZERO);
    let down = down.unwrap_or(Vec2::ZERO);
    let beyond_edge = beyond_edge.unwrap_or(Vec2::ZERO);

    assert!(right.x < -1.5 && right.y.abs() < 1e-6, "right={right}");
    assert!(down.y > 0.75 && down.x.abs() < 1e-6, "down={down}");
    assert!(
        beyond_edge.x < right.x,
        "relative orbit must not clamp at a virtual edge: right={right} beyond={beyond_edge}"
    );
}

#[test]
fn pointer_motion_orbit_delta_uses_crisp_responsive_gain() {
    // The orbit is unbraked: dragging half the smaller viewport dimension
    // must land near a half turn without overshooting.
    let viewport = Vec2::new(400.0, 200.0);
    let right =
        orbit_delta_from_pointer_motion(Vec2::new(100.0, 0.0), viewport).unwrap_or(Vec2::ZERO);

    assert!(
        right.x < -2.75 && right.x > -3.4,
        "orbit gain should feel immediate without becoming twitchy: right={right}"
    );
}

#[test]
fn view_up_remains_perpendicular_at_vertical_pitch() {
    let camera = Camera {
        pitch: core::f32::consts::FRAC_PI_2,
        ..Camera::default()
    };

    let forward = camera.view_direction();
    let up = camera.view_up();

    assert!(forward.is_finite(), "forward={forward}");
    assert!(up.is_finite(), "up={up}");
    assert!(up.length() > 0.9, "up={up}");
    assert!(forward.dot(up).abs() < 1e-4, "forward={forward} up={up}");
}

#[test]
fn view_up_changes_smoothly_near_vertical_pitch() {
    let before = Camera {
        pitch: 1.24,
        ..Camera::default()
    };
    let after = Camera {
        pitch: 1.27,
        ..Camera::default()
    };

    let before_up = before.view_up();
    let after_up = after.view_up();

    assert!(
        before_up.dot(after_up) > 0.99,
        "view up should not roll-jump near vertical orbit: before={before_up} after={after_up}"
    );
}
