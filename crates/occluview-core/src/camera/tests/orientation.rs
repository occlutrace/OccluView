use glam::{Quat, Vec3};

use super::*;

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

#[test]
fn view_up_falls_back_to_world_y_for_a_degenerate_orientation() {
    let camera = Camera {
        orientation: Some(Quat::from_xyzw(0.0, 0.0, 0.0, 0.0)),
        ..Camera::default()
    };

    assert_eq!(camera.view_up(), Vec3::Y);
    assert_eq!(camera.view_direction(), Vec3::ZERO);
}
