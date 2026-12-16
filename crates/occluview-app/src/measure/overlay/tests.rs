//! Tests for the viewport measurement overlay.

#![allow(clippy::expect_used, clippy::panic)]

use eframe::egui;
use glam::Vec3;
use occluview_core::{Camera, CameraProjection};

use crate::i18n::LocaleManager;
use crate::measure::ruler::LinePlacement;
use crate::measure::tool::{
    MeasureMode, MeasureTool, RulerAnchorRef, RulerEndpoint, ThicknessProbe, ThicknessReading,
};
use crate::settings::{RulerLineAngle, UnitDisplay};
use crate::viewer::{project_world_to_viewport, viewport_ray};

use super::{MeasurementOverlay, paint_measurements, ruler_anchor_at, ruler_line_target};

fn camera() -> Camera {
    Camera {
        target: Vec3::ZERO,
        orbit_pivot: Vec3::ZERO,
        distance: 100.0,
        yaw: 0.4,
        pitch: 0.2,
        orientation: None,
        projection: CameraProjection::Orthographic,
        orthographic_height: 80.0,
        fovy: 45.0_f32.to_radians(),
        near: 0.1,
        far: 10_000.0,
    }
}

#[test]
fn world_anchor_reprojects_onto_the_same_model_point_across_orbits() {
    let anchor = Vec3::new(3.0, -2.0, 4.0);
    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 480.0));
    let mut cam = camera();
    let mut screens = Vec::new();
    for _ in 0..4 {
        cam.orbit_view_by(0.35, -0.15);
        let (screen, depth) =
            project_world_to_viewport(&cam, rect, anchor).expect("anchor projects");
        assert!(depth > 0.0, "anchor stays in front of the camera");
        let (origin, direction) = viewport_ray(&cam, rect, screen).expect("ray builds");
        let closest = origin + direction * (anchor - origin).dot(direction);
        assert!(
            closest.distance(anchor) < 1.0e-3,
            "projected pixel must ray back through the anchor"
        );
        screens.push(screen);
    }
    assert!(
        screens.windows(2).any(|pair| pair[0] != pair[1]),
        "orbiting must actually move the projection (test is not vacuous)"
    );
}

#[test]
fn ruler_anchor_hit_test_selects_the_nearest_endpoint() {
    let camera = camera();
    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 480.0));
    let mut tool = MeasureTool::default();
    tool.arm(MeasureMode::Ruler);
    tool.place_ruler_point(Vec3::ZERO);
    tool.place_ruler_point(Vec3::new(4.0, 0.0, 0.0));
    let (screen_b, _) = project_world_to_viewport(&camera, rect, Vec3::new(4.0, 0.0, 0.0))
        .expect("endpoint projects");

    assert_eq!(
        ruler_anchor_at(&camera, rect, &tool, screen_b + egui::vec2(2.0, 1.0)),
        Some(RulerAnchorRef {
            ruler_index: 0,
            endpoint: RulerEndpoint::B,
        })
    );
    assert!(ruler_anchor_at(&camera, rect, &tool, egui::pos2(4.0, 4.0)).is_none());
}

#[test]
fn ruler_anchor_hit_test_prefers_the_nearest_end_inside_the_grab_radius() {
    let camera = camera();
    let mut tool = MeasureTool::default();
    tool.arm(MeasureMode::Ruler);
    let a = Vec3::ZERO;
    let b = Vec3::new(0.5, 0.0, 0.0);
    tool.place_ruler_point(a);
    tool.place_ruler_point(b);
    let pa = screen(a);
    let pb = screen(b);
    assert!(
        (pb - pa).length() > 1.0,
        "the ends must be separately visible"
    );
    let near_a = pa + (pb - pa) * 0.25;
    assert_eq!(
        ruler_anchor_at(&camera, rect(), &tool, near_a),
        Some(RulerAnchorRef {
            ruler_index: 0,
            endpoint: RulerEndpoint::A
        })
    );
    let near_b = pb + (pa - pb) * 0.25;
    assert_eq!(
        ruler_anchor_at(&camera, rect(), &tool, near_b),
        Some(RulerAnchorRef {
            ruler_index: 0,
            endpoint: RulerEndpoint::B
        })
    );
}

fn rect() -> egui::Rect {
    egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 480.0))
}

fn screen(point: Vec3) -> egui::Pos2 {
    project_world_to_viewport(&camera(), rect(), point)
        .expect("point projects")
        .0
}

#[test]
fn ruler_handles_stay_reachable_behind_the_orthographic_eye() {
    let behind_eye = Camera {
        distance: 10.0,
        yaw: 0.0,
        pitch: 0.0,
        ..camera()
    };
    let mut tool = MeasureTool::default();
    tool.arm(MeasureMode::Ruler);
    let a = Vec3::new(-8.0, 0.0, 50.0);
    let b = Vec3::new(8.0, 0.0, 50.0);
    tool.place_ruler_point(a);
    tool.place_ruler_point(b);
    let (screen_b, depth_b) =
        project_world_to_viewport(&behind_eye, rect(), b).expect("endpoint projects");
    assert!(
        depth_b < 0.0,
        "the fixture must place the endpoint behind the orthographic eye"
    );
    assert_eq!(
        ruler_anchor_at(&behind_eye, rect(), &tool, screen_b),
        Some(RulerAnchorRef {
            ruler_index: 0,
            endpoint: RulerEndpoint::B,
        })
    );

    tool.place_ruler_point(Vec3::new(0.0, 12.0, 50.0));
    let on_line = project_world_to_viewport(&behind_eye, rect(), Vec3::new(2.0, 0.0, 50.0))
        .expect("line point projects")
        .0;
    let target = ruler_line_target(&behind_eye, rect(), &tool, on_line, RulerLineAngle::Free);
    assert!(
        matches!(target, Some((0, LinePlacement::At(t))) if (t - 0.625).abs() < 1.0e-4),
        "a ruler line behind the eye must stay targetable: {target:?}"
    );
}

fn tool_with_pending_over_a_ruler() -> MeasureTool {
    let mut tool = MeasureTool::default();
    tool.arm(MeasureMode::Ruler);
    tool.place_ruler_point(Vec3::new(-10.0, 0.0, 0.0));
    tool.place_ruler_point(Vec3::new(10.0, 0.0, 0.0));
    tool.place_ruler_point(Vec3::new(1.0, 12.0, 3.0));
    tool
}

#[test]
fn a_click_near_a_ruler_line_targets_it_only_with_an_anchor_pending() {
    let camera = camera();
    let tool = tool_with_pending_over_a_ruler();
    let on_line = screen(Vec3::new(4.0, 0.0, 0.0));
    let normal = (screen(Vec3::new(10.0, 0.0, 0.0)) - screen(Vec3::new(-10.0, 0.0, 0.0)))
        .normalized()
        .rot90();
    let beside_line = on_line + normal * 4.0;
    assert_eq!(
        ruler_line_target(
            &camera,
            rect(),
            &tool,
            beside_line,
            RulerLineAngle::Perpendicular
        ),
        Some((0, LinePlacement::Perpendicular))
    );
    let off_line = on_line + normal * 20.0;
    assert_eq!(
        ruler_line_target(&camera, rect(), &tool, off_line, RulerLineAngle::Free),
        None
    );

    let mut completed = tool_with_pending_over_a_ruler();
    completed.clear_measurements();
    completed.place_ruler_point(Vec3::new(-10.0, 0.0, 0.0));
    completed.place_ruler_point(Vec3::new(10.0, 0.0, 0.0));
    assert_eq!(
        ruler_line_target(&camera, rect(), &completed, on_line, RulerLineAngle::Free),
        None,
        "without a pending anchor a click on the line is an ordinary pick"
    );
}

#[test]
fn an_end_handle_is_a_drag_target_not_a_line_target() {
    let camera = camera();
    let tool = tool_with_pending_over_a_ruler();
    let end = screen(Vec3::new(10.0, 0.0, 0.0));
    assert!(ruler_anchor_at(&camera, rect(), &tool, end).is_some());
    for angle in RulerLineAngle::OPTIONS {
        assert_eq!(ruler_line_target(&camera, rect(), &tool, end, angle), None);
    }
}

#[test]
fn with_any_angle_the_end_follows_the_pointer_along_the_line() {
    let camera = camera();
    for x in [-5.0_f32, -1.5, 3.0, 6.0] {
        let mut tool = tool_with_pending_over_a_ruler();
        let pointer = screen(Vec3::new(x, 0.0, 0.0));
        let (base, placement) =
            ruler_line_target(&camera, rect(), &tool, pointer, RulerLineAngle::Free)
                .expect("over the line");
        assert_eq!(base, 0);
        let LinePlacement::At(t) = placement else {
            panic!("any angle places along the line, not at the foot");
        };
        assert!((t - (x + 10.0) / 20.0).abs() < 1.0e-4, "x {x}: t {t}");
        tool.place_on_line(base, placement).expect("placed");
        let placed = tool.ruler_segment(1).expect("second ruler");
        assert!(placed.b.distance(Vec3::new(x, 0.0, 0.0)) < 1.0e-3);
        let foot = placed.foot.expect("on the line");
        assert!(!foot.perpendicular);
        let a = Vec3::new(1.0, 12.0, 3.0) - placed.b;
        let expected = f64::from(a.x.abs() / a.length()).acos().to_degrees();
        let angle = foot.angle_deg.expect("an angle");
        assert!(
            (angle - expected).abs() < 1.0e-2,
            "x {x}: {angle} vs {expected}"
        );
    }
}

#[test]
fn an_end_on_a_line_is_a_drag_handle() {
    let camera = camera();
    let mut tool = tool_with_pending_over_a_ruler();
    tool.place_on_line(0, LinePlacement::Perpendicular)
        .expect("perpendicular placed");
    let segment = tool.ruler_segments()[1];
    assert_eq!(
        ruler_anchor_at(&camera, rect(), &tool, screen(segment.b)),
        Some(RulerAnchorRef {
            ruler_index: 1,
            endpoint: RulerEndpoint::B,
        })
    );
    assert_eq!(
        ruler_anchor_at(&camera, rect(), &tool, screen(segment.a)),
        Some(RulerAnchorRef {
            ruler_index: 1,
            endpoint: RulerEndpoint::A,
        })
    );
}

#[test]
fn painting_every_overlay_state_does_not_panic() {
    // Label chips lay out text, which needs the font atlas of a real `Ui`.
    egui::__run_test_ui(|ui| {
        let painter = ui.painter();
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 480.0));
        let mut tool = MeasureTool::default();
        tool.arm(MeasureMode::Ruler);
        tool.place_ruler_point(Vec3::ZERO);
        tool.place_ruler_point(Vec3::new(5.0, 5.0, 0.0));
        tool.place_ruler_point(Vec3::new(1.0, 2.0, 3.0));
        tool.set_probe(ThicknessProbe {
            entry: Vec3::new(2.0, 0.0, 0.0),
            reading: ThicknessReading::Wall {
                exit: Vec3::new(1.0, 0.0, 0.0),
                thickness_mm: 1.0,
            },
        });
        paint_measurements(MeasurementOverlay {
            painter,
            camera: &camera(),
            viewport_rect: rect,
            tool: &tool,
            unit: UnitDisplay::Millimeters,
            hover: Some(egui::pos2(100.0, 100.0)),
            line_angle: RulerLineAngle::Free,
            locale: &LocaleManager::for_tests(),
        });
        tool.set_probe(ThicknessProbe {
            entry: Vec3::new(2.0, 0.0, 0.0),
            reading: ThicknessReading::Open,
        });
        paint_measurements(MeasurementOverlay {
            painter,
            camera: &camera(),
            viewport_rect: rect,
            tool: &tool,
            unit: UnitDisplay::Millimeters,
            hover: None,
            line_angle: RulerLineAngle::Free,
            locale: &LocaleManager::for_tests(),
        });
        let mut on_lines = tool_with_pending_over_a_ruler();
        let hover = screen(Vec3::new(4.0, 0.0, 0.0));
        for angle in RulerLineAngle::OPTIONS {
            paint_measurements(MeasurementOverlay {
                painter,
                camera: &camera(),
                viewport_rect: rect,
                tool: &on_lines,
                unit: UnitDisplay::Millimeters,
                hover: Some(hover),
                line_angle: angle,
                locale: &LocaleManager::for_tests(),
            });
        }
        on_lines.place_on_line(0, LinePlacement::Perpendicular);
        for (start, placement) in [
            (Vec3::new(30.0, 5.0, 0.0), LinePlacement::Perpendicular),
            (Vec3::new(10.0, 0.0, 0.0), LinePlacement::Perpendicular),
            (Vec3::new(3.0, 8.0, 0.0), LinePlacement::At(0.2)),
            (Vec3::new(3.0, 8.0, 0.0), LinePlacement::At(1.8)),
            (Vec3::new(2.0, 8.0, 0.0), LinePlacement::At(0.6)),
            (Vec3::new(-20.0, 0.0, 0.0), LinePlacement::At(0.5)),
            (Vec3::new(0.0, 0.0, 0.0), LinePlacement::At(0.5)),
        ] {
            on_lines.place_ruler_point(start);
            on_lines.place_on_line(0, placement);
        }
        paint_measurements(MeasurementOverlay {
            painter,
            camera: &camera(),
            viewport_rect: rect,
            tool: &on_lines,
            unit: UnitDisplay::Inches,
            hover: None,
            line_angle: RulerLineAngle::Free,
            locale: &LocaleManager::for_tests(),
        });
        tool.clear_measurements();
        tool.place_ruler_point(Vec3::X);
        tool.place_ruler_point(Vec3::X);
        paint_measurements(MeasurementOverlay {
            painter,
            camera: &camera(),
            viewport_rect: rect,
            tool: &tool,
            unit: UnitDisplay::Millimeters,
            hover: None,
            line_angle: RulerLineAngle::Free,
            locale: &LocaleManager::for_tests(),
        });
    });
}
