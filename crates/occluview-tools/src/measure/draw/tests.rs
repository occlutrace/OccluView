//! Tests for measure overlay drawing primitives and labels.

use eframe::egui;
use glam::Vec2;
use occluview_geometry::closest_param_on_segment_2d;

use crate::ui::theme;

use super::{
    ANGLE_ARC_RADIUS_PX, accent_dot, anchor_dot, angle_arc, angle_label_anchor, clip_segment,
    extension, label_center_beside, label_chip, label_chip_beside, normalized_direction,
    right_angle_mark, segment, thickness_ray,
};

#[test]
fn primitives_paint_without_panic_at_extreme_coords() {
    egui::__run_test_ui(|ui| {
        let painter = ui.painter();
        for &(a, b) in &[
            (egui::pos2(10.0, 10.0), egui::pos2(120.0, 90.0)),
            (egui::pos2(0.0, 0.0), egui::pos2(0.0, 0.0)),
            (egui::pos2(-1.0e6, 5.0e5), egui::pos2(1.0e6, -5.0e5)),
            (
                egui::pos2(f32::MAX, f32::MIN),
                egui::pos2(f32::MIN, f32::MAX),
            ),
        ] {
            segment(painter, a, b);
            anchor_dot(painter, a);
            accent_dot(painter, b);
            label_chip(
                painter,
                a,
                "1.23 mm",
                theme::ThemeTokens::from_painter(painter).text(),
            );
            thickness_ray(painter, a, b, "1.23 mm");
            label_chip_beside(painter, a, b, "1.23 mm", Some(b));
            right_angle_mark(painter, a, b - a, egui::vec2(0.0, 1.0));
            right_angle_mark(painter, a, egui::Vec2::ZERO, egui::vec2(0.0, 1.0));
            let _ = angle_arc(painter, a, b - a, egui::vec2(0.0, 1.0));
            let _ = angle_arc(painter, a, egui::Vec2::ZERO, egui::vec2(0.0, 1.0));
            extension(painter, a, b);
        }
        label_chip(
            painter,
            egui::pos2(50.0, 50.0),
            "",
            theme::ThemeTokens::from_painter(painter).text(),
        );
        label_chip(
            painter,
            egui::pos2(50.0, 50.0),
            "open: no opposite wall",
            theme::ThemeTokens::from_painter(painter).text_weak(),
        );
    });
}

#[test]
fn a_label_beside_a_segment_clears_it_at_every_angle() {
    let size = egui::vec2(52.0, 16.0);
    let center = egui::pos2(300.0, 200.0);
    for step in 0_u8..24 {
        let angle = std::f32::consts::TAU * f32::from(step) / 24.0;
        let offset = egui::vec2(angle.cos(), angle.sin()) * 40.0;
        let (a, b) = (center - offset, center + offset);
        let label = egui::Rect::from_center_size(label_center_beside(a, b, size, None), size);
        // Nearest point of the label box to the segment: sample its outline.
        let nearest = (0_u8..=40)
            .flat_map(|i| {
                let f = f32::from(i) / 40.0;
                [
                    label.lerp_inside(egui::vec2(f, 0.0)),
                    label.lerp_inside(egui::vec2(f, 1.0)),
                    label.lerp_inside(egui::vec2(0.0, f)),
                    label.lerp_inside(egui::vec2(1.0, f)),
                ]
            })
            .map(|p| {
                let (_, distance_sq) = closest_param_on_segment_2d(
                    Vec2::new(p.x, p.y),
                    Vec2::new(a.x, a.y),
                    Vec2::new(b.x, b.y),
                );
                distance_sq.sqrt()
            })
            .fold(f32::INFINITY, f32::min);
        assert!(
            nearest >= theme::metrics::SPACE_S - 0.5,
            "step {step}: label {nearest} px from its segment"
        );
    }
}

#[test]
fn a_label_moves_to_the_far_side_of_a_crossing_stroke() {
    let size = egui::vec2(52.0, 16.0);
    let (a, b) = (egui::pos2(100.0, 200.0), egui::pos2(300.0, 200.0));
    let above = egui::pos2(200.0, 120.0);
    let below = egui::pos2(200.0, 280.0);
    assert!(label_center_beside(a, b, size, Some(above)).y > 200.0);
    assert!(label_center_beside(a, b, size, Some(below)).y < 200.0);
    assert!(
        label_center_beside(a, b, size, None).y < 200.0,
        "a horizontal segment labels above by default"
    );
    let vertical = label_center_beside(
        egui::pos2(200.0, 100.0),
        egui::pos2(200.0, 300.0),
        size,
        None,
    );
    assert!(vertical.x > 200.0, "a vertical segment labels to the right");
}

/// The arc spans the short way and labels the bisector.
#[test]
fn the_angle_arc_spans_the_smaller_opening_and_labels_its_bisector() {
    let corner = egui::pos2(200.0, 200.0);
    let along = egui::vec2(1.0, 0.0);
    let up_left = egui::vec2(-1.0, -1.0);
    egui::__run_test_ui(|ui| {
        let painter = ui.painter();
        let label = angle_arc(painter, corner, along, up_left).expect("an arc");
        let offset = label - corner;
        assert!(
            (offset.length() - (ANGLE_ARC_RADIUS_PX + theme::metrics::SPACE_XL)).abs() < 1.0e-3
        );
        let bisector_angle = offset.y.atan2(offset.x).to_degrees();
        assert!((bisector_angle + 67.5).abs() < 1.0e-3, "{bisector_angle}");
        assert!(angle_arc(painter, corner, egui::Vec2::ZERO, along).is_none());
    });
    let opposite = angle_label_anchor(corner, along, -along).expect("a label");
    assert!(
        (opposite - corner).x.abs() < 1.0e-3,
        "a straight angle labels off the line, not on it"
    );
}

#[test]
fn clip_keeps_the_visible_part_of_a_segment() {
    let rect = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(100.0, 100.0));
    let inside = (egui::pos2(10.0, 10.0), egui::pos2(90.0, 50.0));
    assert_eq!(clip_segment(inside.0, inside.1, rect), Some(inside));
    assert_eq!(
        clip_segment(egui::pos2(50.0, 50.0), egui::pos2(1.0e9, 50.0), rect),
        Some((egui::pos2(50.0, 50.0), egui::pos2(100.0, 50.0)))
    );
    assert_eq!(
        clip_segment(egui::pos2(-50.0, 50.0), egui::pos2(150.0, 50.0), rect),
        Some((egui::pos2(0.0, 50.0), egui::pos2(100.0, 50.0)))
    );
    assert_eq!(
        clip_segment(egui::pos2(-50.0, -10.0), egui::pos2(150.0, -10.0), rect),
        None
    );
    assert_eq!(
        clip_segment(egui::pos2(250.0, 0.0), egui::pos2(0.0, 250.0), rect),
        None,
        "a diagonal that misses the corner is outside"
    );
    assert_eq!(
        clip_segment(
            egui::pos2(f32::MAX, f32::MIN),
            egui::pos2(f32::MIN, f32::MAX),
            rect
        ),
        None
    );
    assert_eq!(
        clip_segment(egui::pos2(f32::NAN, 0.0), egui::pos2(1.0, 1.0), rect),
        None
    );
}

#[test]
fn normalized_direction_rejects_short_and_non_finite_vectors() {
    assert!(
        normalized_direction(egui::vec2(5.0e-4, 0.0)).is_none(),
        "length below the 1.0e-3 floor"
    );
    assert!(
        normalized_direction(egui::vec2(2.0e-3, 0.0)).is_some(),
        "length above the 1.0e-3 floor"
    );
    assert!(
        normalized_direction(egui::vec2(f32::NAN, 0.0)).is_none(),
        "NaN length"
    );
    assert!(
        normalized_direction(egui::vec2(f32::INFINITY, 0.0)).is_none(),
        "infinite length"
    );
}

#[test]
fn straight_angle_label_sits_past_the_arc() {
    let corner = egui::pos2(200.0, 200.0);
    let from = egui::vec2(1.0, 0.0);
    egui::__run_test_ui(|ui| {
        let label = angle_arc(ui.painter(), corner, from, -from).expect("a straight angle arc");
        let offset = label - corner;
        // start = 0 and cross = +0, so atan2(+0, -1) = +pi: the drawn arc runs
        // from 0 through +pi/2 (corner + (0, +18)) to +pi, and the label must
        // sit past that arc, at corner + (0, +(18 + 16)).
        assert!(
            offset.y > 0.0,
            "the straight-angle label must lie past the drawn arc, got {offset:?}"
        );
        assert!(
            (offset.length() - (ANGLE_ARC_RADIUS_PX + theme::metrics::SPACE_XL)).abs() < 1.0e-3,
            "the label keeps the established arc gap: {offset:?}"
        );
        let near = egui::vec2(-0.999_999_9, 0.000_5);
        let label = angle_arc(ui.painter(), corner, from, near).expect("a near-straight arc");
        let offset = label - corner;
        // sweep = atan2(0.0005, -0.9999999) is just under +pi, so the arc
        // midpoint still lies on +y and the label must remain past the arc.
        assert!(
            offset.y > 0.0,
            "the near-straight-angle label must stay past its arc, got {offset:?}"
        );
    });
}
