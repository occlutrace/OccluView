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
