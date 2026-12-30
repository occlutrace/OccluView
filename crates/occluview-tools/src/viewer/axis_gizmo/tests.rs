use super::*;

#[test]
fn axis_gizmo_projects_rotating_axes_and_only_endpoints_are_clickable() {
    let camera = Camera {
        target: Vec3::ZERO,
        distance: 100.0,
        yaw: 0.55,
        pitch: 0.45,
        ..Camera::default()
    };
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1200.0, 800.0));
    let gizmo = axis_gizmo_markers(&camera, viewport, None);
    assert!(gizmo.is_some(), "camera basis should be valid");
    let Some((center, markers)) = gizmo else {
        panic!("required test setup or expected result was missing");
    };

    assert_eq!(markers.len(), 6);
    for marker in &markers {
        assert!(marker.projected_length > 0.0);
        assert_eq!(
            axis_gizmo_hit(&markers, center, marker.endpoint),
            Some(marker.axis)
        );
    }
    assert!(axis_gizmo_hit(&markers, center, center).is_none());
}

#[test]
fn axis_gizmo_lives_bottom_right_and_lifts_above_section_panel() {
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1600.0, 900.0));
    let home = axis_gizmo_footprint_for(viewport, None);
    assert!(home.right() < viewport.right());
    assert!(home.bottom() < viewport.bottom());
    assert!(home.left() > viewport.center().x);
    assert!(home.top() > viewport.center().y);

    let panel = egui::Rect::from_min_size(egui::pos2(1240.0, 470.0), egui::vec2(352.0, 389.0));
    let lifted = axis_gizmo_footprint_for(viewport, Some(panel));
    assert!(!lifted.intersects(panel));
    assert!(lifted.bottom() <= panel.top());
}

#[test]
fn axis_gizmo_palette_changes_with_the_viewport_background() {
    let light = axis_gizmo_palette(ViewportBackground::White);
    let dark = axis_gizmo_palette(ViewportBackground::Dark);

    assert_ne!(light.hub_fill, dark.hub_fill);
    assert_ne!(light.label, dark.label);
}

#[test]
fn axis_gizmo_stays_inside_a_short_viewport_with_a_section_panel() {
    for size in [egui::vec2(800.0, 100.0), egui::vec2(80.0, 60.0)] {
        let viewport = egui::Rect::from_min_size(egui::pos2(400.0, 30.0), size);
        let panel = egui::Rect::from_min_size(viewport.min, egui::vec2(352.0, 389.0));
        let center = axis_gizmo_center(viewport, Some(panel));
        assert!(viewport.contains(center), "{center:?} outside {viewport:?}");
    }
}

#[test]
fn non_finite_viewports_do_not_panic_placement() {
    let bad = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(f32::NAN, 400.0));
    let panel = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320.0, 400.0));
    let footprint = axis_gizmo_footprint_for(bad, Some(panel));
    assert!(footprint.center().is_finite());
    let bad_panel = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(f32::NAN, 400.0));
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let _ = axis_gizmo_footprint_for(viewport, Some(bad_panel));
}

#[test]
fn a_short_axis_endpoint_is_clickable() {
    let pitch = (8.0_f32 / AXIS_GIZMO_ARM_PX).asin();
    let camera = Camera {
        yaw: 0.0,
        pitch,
        ..Camera::default()
    };
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let Some((center, markers)) = axis_gizmo_markers(&camera, viewport, None) else {
        panic!("required test setup or expected result was missing");
    };
    let Some(marker) = markers
        .iter()
        .find(|marker| marker.axis == CameraAxisView::PositiveZ)
    else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        (marker.projected_length - 8.0).abs() < 0.01,
        "fixture axis should project to 8 points: {}",
        marker.projected_length
    );
    assert_eq!(
        axis_gizmo_hit(&markers, center, marker.endpoint),
        Some(marker.axis),
        "clicking a drawn endpoint must snap to its axis"
    );
}
