//! Tests for pointer orbit deltas and scroll zoom factors.

use glam::Vec2;

use super::*;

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
    let viewport = Vec2::new(400.0, 200.0);
    let right =
        orbit_delta_from_pointer_motion(Vec2::new(100.0, 0.0), viewport).unwrap_or(Vec2::ZERO);

    assert!(
        right.x < -2.75 && right.x > -3.4,
        "orbit gain should feel immediate without becoming twitchy: right={right}"
    );
}

#[test]
fn orbit_gain_scales_speed_without_flipping_direction() {
    let viewport = Vec2::new(800.0, 600.0);
    let right = orbit_delta_from_pointer_motion(Vec2::new(120.0, 0.0), viewport);
    let down = orbit_delta_from_pointer_motion(Vec2::new(0.0, 120.0), viewport);
    assert!(right.is_some() && down.is_some(), "drags must map");
    let right = right.unwrap_or(Vec2::ZERO);
    let down = down.unwrap_or(Vec2::ZERO);

    assert!(right.x < 0.0, "rightward drag flipped: {right}");
    assert!(down.y > 0.0, "downward drag flipped: {down}");

    let half_min =
        orbit_delta_from_pointer_motion(Vec2::new(300.0, 0.0), viewport).unwrap_or(Vec2::ZERO);
    assert!(
        half_min.x.abs() >= core::f32::consts::PI * 0.9,
        "orbit gain too low: {} rad for a half-viewport drag",
        half_min.x.abs()
    );
}

#[test]
fn zoom_direction_is_pinned_scroll_up_zooms_in() {
    assert!((zoom_factor_from_scroll(0.0) - 1.0).abs() < 1e-6);
    assert!(
        zoom_factor_from_scroll(120.0) < 1.0,
        "scroll up must zoom in"
    );
    assert!(
        zoom_factor_from_scroll(-120.0) > 1.0,
        "scroll down must zoom out"
    );

    let per_notch = 1.0 / zoom_factor_from_scroll(120.0);
    assert!(
        (1.25..2.0).contains(&per_notch),
        "per-notch zoom drifted out of the crisp band: {per_notch}"
    );
}

#[test]
fn non_finite_scroll_is_no_zoom() {
    assert_eq!(zoom_factor_from_scroll(f32::NAN), 1.0);
    assert_eq!(zoom_factor_from_scroll(f32::INFINITY), 1.0);
    assert_eq!(zoom_factor_from_scroll(f32::NEG_INFINITY), 1.0);
}

#[test]
fn extreme_finite_scroll_returns_unit_factor() {
    assert_eq!(zoom_factor_from_scroll(f32::MAX), 1.0);
    assert_eq!(zoom_factor_from_scroll(-f32::MAX), 1.0);
}

#[test]
fn orbit_delta_rejects_invalid_input_and_near_zero_motion() {
    let viewport = Vec2::new(400.0, 200.0);

    assert!(orbit_delta_from_pointer_motion(Vec2::new(f32::NAN, 0.0), viewport).is_none());
    assert!(orbit_delta_from_pointer_motion(Vec2::new(1.0, 0.0), Vec2::new(0.0, 200.0)).is_none());
    assert!(orbit_delta_from_pointer_motion(Vec2::new(1.0e-6, 0.0), viewport).is_none());
}

#[test]
fn orbit_delta_rejects_an_overflowing_drag() {
    assert!(
        orbit_delta_from_pointer_motion(Vec2::new(f32::MAX, 0.0), Vec2::new(1.0, 1.0)).is_none()
    );
}
