use glam::Vec2;

use super::*;

#[test]
fn focus_on_resets_the_view_center_and_orbit_pivot_to_the_picked_surface() {
    let mut camera = Camera::default();
    camera.zoom_at_screen_point(0.5, Vec2::new(620.0, 180.0), Vec2::new(800.0, 600.0));
    let picked_surface = Vec3::new(12.0, -3.0, 7.0);

    camera.focus_on(picked_surface);

    assert_eq!(camera.target, picked_surface);
    assert_eq!(camera.orbit_pivot, picked_surface);
}

#[test]
fn focus_on_ignores_non_finite_points() {
    let mut camera = Camera {
        target: Vec3::new(1.0, 2.0, 3.0),
        orbit_pivot: Vec3::new(4.0, 5.0, 6.0),
        ..Camera::default()
    };
    let before = camera;

    camera.focus_on(Vec3::new(f32::NAN, 0.0, 0.0));
    camera.focus_on(Vec3::new(0.0, f32::INFINITY, 0.0));

    assert_eq!(camera, before);
}
