//! Tests for the measurement tool state and reading formatting.

#![allow(clippy::expect_used, reason = "test bodies unwrap expected fixtures")]

use super::*;
use crate::i18n::LocaleManager;
use crate::measure::format::format_mm;

#[test]
fn ruler_pairs_complete_and_accumulate() {
    let mut tool = MeasureTool::default();
    tool.arm(MeasureMode::Ruler);
    assert!(tool.is_active());
    assert!(tool.place_ruler_point(Vec3::ZERO).is_none());
    assert_eq!(tool.pending_anchor(), Some(Vec3::ZERO));
    let first = tool.place_ruler_point(Vec3::new(3.0, 4.0, 0.0));
    assert_eq!(first, Some(5.0));
    assert!(tool.pending_anchor().is_none());
    assert!(tool.place_ruler_point(Vec3::new(1.0, 0.0, 0.0)).is_none());
    assert!(tool.place_ruler_point(Vec3::new(1.0, 0.0, 2.0)).is_some());
    assert_eq!(tool.ruler_segments().len(), 2);
}

#[test]
fn clicking_the_same_point_twice_reads_zero_not_nan() {
    let mut tool = MeasureTool::default();
    tool.arm(MeasureMode::Ruler);
    let p = Vec3::new(7.5, -2.0, 1.0);
    tool.place_ruler_point(p);
    let distance = tool.place_ruler_point(p).expect("completed pair");
    assert_eq!(format_mm(distance, &LocaleManager::for_tests()), "0.00 mm");
}

#[test]
fn non_finite_clicks_are_refused() {
    let mut tool = MeasureTool::default();
    tool.arm(MeasureMode::Ruler);
    assert!(tool.place_ruler_point(Vec3::NAN).is_none());
    assert!(tool.pending_anchor().is_none());
}

#[test]
fn rmb_clear_keeps_the_tool_armed_and_esc_disarm_drops_overlays() {
    let mut tool = MeasureTool::default();
    tool.arm(MeasureMode::Ruler);
    tool.place_ruler_point(Vec3::ZERO);
    tool.place_ruler_point(Vec3::X);
    assert!(tool.clear_measurements(), "there was something to clear");
    assert!(tool.is_active(), "RMB clear keeps the tool armed");
    assert!(!tool.clear_measurements(), "second clear is a no-op");
    tool.place_ruler_point(Vec3::ZERO);
    tool.disarm();
    assert!(!tool.is_active());
    assert!(tool.ruler_segments().is_empty() && tool.pending_anchor().is_none());
}

#[test]
fn menu_toggle_arms_disarms_and_kills_the_cut_tool() {
    assert_eq!(
        apply_menu_toggle(None, true, MeasureMode::Ruler),
        (Some(MeasureMode::Ruler), true)
    );
    assert_eq!(
        apply_menu_toggle(Some(MeasureMode::Ruler), false, MeasureMode::Ruler),
        (None, false)
    );
    assert_eq!(
        apply_menu_toggle(Some(MeasureMode::Ruler), false, MeasureMode::Thickness),
        (Some(MeasureMode::Thickness), false)
    );
}

#[test]
fn completed_ruler_endpoints_can_be_dragged_without_rebuilding_the_pair() {
    let mut tool = MeasureTool::default();
    tool.arm(MeasureMode::Ruler);
    tool.place_ruler_point(Vec3::ZERO);
    tool.place_ruler_point(Vec3::X * 2.0);
    let anchor = RulerAnchorRef {
        ruler_index: 0,
        endpoint: RulerEndpoint::B,
    };
    assert!(tool.begin_ruler_drag(anchor));
    assert_eq!(tool.update_ruler_drag(Vec3::Y * 3.0), Some(3.0));
    assert_eq!(tool.ruler_segments()[0].a, Vec3::ZERO);
    assert_eq!(tool.ruler_segments()[0].b, Vec3::Y * 3.0);
    tool.end_ruler_drag();
    assert!(tool.dragged_ruler_anchor().is_none());
}

#[test]
fn cancel_live_ruler_drag_restores_pose_but_keeps_annotations_and_tool() {
    let mut tool = MeasureTool::default();
    tool.arm(MeasureMode::Ruler);
    tool.place_ruler_point(Vec3::ZERO);
    tool.place_ruler_point(Vec3::X * 2.0);
    let before = tool.ruler_segment(0).expect("completed ruler");
    let anchor = RulerAnchorRef {
        ruler_index: 0,
        endpoint: RulerEndpoint::B,
    };

    assert!(tool.begin_ruler_drag(anchor));
    assert_eq!(tool.update_ruler_drag(Vec3::Y * 3.0), Some(3.0));
    assert!(tool.cancel_ruler_drag());

    assert_eq!(tool.ruler_segment(0), Some(before));
    assert_eq!(tool.ruler_count(), 1);
    assert!(tool.dragged_ruler_anchor().is_none());
    assert_eq!(tool.mode(), Some(MeasureMode::Ruler));
    assert!(!tool.cancel_ruler_drag());
}

#[test]
fn a_drag_follows_the_pointer_only_after_it_moves_and_then_stays_live() {
    let mut tool = MeasureTool::default();
    tool.arm(MeasureMode::Ruler);
    tool.place_ruler_point(Vec3::ZERO);
    tool.place_ruler_point(Vec3::X);
    let anchor = RulerAnchorRef {
        ruler_index: 0,
        endpoint: RulerEndpoint::A,
    };
    assert!(tool.begin_ruler_drag(anchor));
    assert!(
        !tool.ruler_drag_follows(false),
        "a press alone moves nothing"
    );
    assert!(tool.ruler_drag_follows(true));
    assert!(
        tool.ruler_drag_follows(false),
        "back over the press point the drag stays live"
    );
    tool.end_ruler_drag();
    assert!(tool.begin_ruler_drag(anchor));
    assert!(!tool.ruler_drag_follows(false), "each drag starts still");
}

#[test]
fn arming_or_disarming_clears_a_latched_drag_follow() {
    let mut tool = MeasureTool::default();
    tool.arm(MeasureMode::Ruler);
    tool.place_ruler_point(Vec3::ZERO);
    tool.place_ruler_point(Vec3::X);
    let anchor = RulerAnchorRef {
        ruler_index: 0,
        endpoint: RulerEndpoint::A,
    };
    assert!(tool.begin_ruler_drag(anchor));
    assert!(tool.ruler_drag_follows(true));
    tool.arm(MeasureMode::Thickness);
    assert!(!tool.drag_moved);
    assert!(tool.begin_ruler_drag(anchor));
    assert!(tool.ruler_drag_follows(true));
    tool.disarm();
    assert!(!tool.drag_moved);
}

#[test]
fn a_pending_anchor_ends_on_a_ruler_line_where_the_preview_showed() {
    for (placement, end, length) in [
        (LinePlacement::Perpendicular, Vec3::new(1.0, 0.0, 0.0), 25.0),
        (
            LinePlacement::At(0.75),
            Vec3::new(8.0, 0.0, 0.0),
            (49.0_f64 + 576.0 + 49.0).sqrt(),
        ),
    ] {
        let mut tool = MeasureTool::default();
        tool.arm(MeasureMode::Ruler);
        tool.place_ruler_point(Vec3::new(-16.0, 0.0, 0.0));
        tool.place_ruler_point(Vec3::new(16.0, 0.0, 0.0));
        assert!(
            tool.place_on_line(0, placement).is_none(),
            "no pending anchor: nothing to start from"
        );
        tool.place_ruler_point(Vec3::new(1.0, 24.0, 7.0));
        let preview = tool
            .line_preview(0, placement)
            .expect("preview while pending");
        let placed_length = tool.place_on_line(0, placement).expect("placed");
        assert!((placed_length - length).abs() < 1.0e-5);
        assert!(tool.pending_anchor().is_none());
        let placed = tool.ruler_segment(1).expect("second ruler");
        assert_eq!(
            placed, preview,
            "the click places exactly what was previewed"
        );
        assert_eq!(placed.b, end);
        assert_eq!(
            placed.foot.map(|foot| foot.perpendicular),
            Some(placement == LinePlacement::Perpendicular)
        );
    }
}

#[test]
fn ending_on_a_missing_ruler_or_nowhere_keeps_the_anchor_pending() {
    let mut tool = MeasureTool::default();
    tool.arm(MeasureMode::Ruler);
    tool.place_ruler_point(Vec3::ZERO);
    assert!(
        tool.place_on_line(0, LinePlacement::Perpendicular)
            .is_none()
    );
    assert_eq!(tool.pending_anchor(), Some(Vec3::ZERO));
    assert!(tool.line_preview(0, LinePlacement::At(0.5)).is_none());
    tool.place_ruler_point(Vec3::X * 4.0);
    tool.place_ruler_point(Vec3::Y);
    assert!(tool.place_on_line(0, LinePlacement::At(f32::NAN)).is_none());
    assert_eq!(tool.pending_anchor(), Some(Vec3::Y));
}

#[test]
fn an_end_on_a_line_slides_along_it_and_never_onto_the_surface() {
    let mut tool = MeasureTool::default();
    tool.arm(MeasureMode::Ruler);
    tool.place_ruler_point(Vec3::ZERO);
    tool.place_ruler_point(Vec3::X * 10.0);
    tool.place_ruler_point(Vec3::new(3.0, 4.0, 0.0));
    tool.place_on_line(0, LinePlacement::Perpendicular);
    let end = RulerAnchorRef {
        ruler_index: 1,
        endpoint: RulerEndpoint::B,
    };
    assert!(tool.begin_ruler_drag(end));
    assert_eq!(tool.dragged_line_end_base(), Some(0));
    assert_eq!(
        tool.update_ruler_drag(Vec3::new(5.0, 5.0, 5.0)),
        None,
        "a surface point is not a place on the line"
    );
    assert_eq!(tool.update_line_end_drag(LinePlacement::At(0.6)), Some(5.0));
    let slid = tool.ruler_segment(1).expect("second ruler");
    assert_eq!(slid.b, Vec3::new(6.0, 0.0, 0.0));
    let foot = slid.foot.expect("still on the line");
    assert!(!foot.perpendicular);
    let angle = foot.angle_deg.expect("an angle");
    assert!((angle - 53.130_102).abs() < 1.0e-4, "angle {angle}");
    assert_eq!(
        tool.update_line_end_drag(LinePlacement::Perpendicular),
        Some(4.0)
    );
    tool.end_ruler_drag();
    assert_eq!(tool.dragged_line_end_base(), None);
}

#[test]
fn dragging_the_start_keeps_a_perpendicular_square_and_a_place_where_it_is() {
    let mut tool = MeasureTool::default();
    tool.arm(MeasureMode::Ruler);
    tool.place_ruler_point(Vec3::ZERO);
    tool.place_ruler_point(Vec3::X * 10.0);
    tool.place_ruler_point(Vec3::new(3.0, 4.0, 0.0));
    tool.place_on_line(0, LinePlacement::Perpendicular);
    tool.place_ruler_point(Vec3::new(3.0, 4.0, 0.0));
    tool.place_on_line(0, LinePlacement::At(0.3));
    for ruler_index in [1, 2] {
        assert!(tool.begin_ruler_drag(RulerAnchorRef {
            ruler_index,
            endpoint: RulerEndpoint::A,
        }));
        assert_eq!(tool.dragged_line_end_base(), None);
        tool.update_ruler_drag(Vec3::new(7.0, 6.0, 0.0));
        tool.end_ruler_drag();
    }
    let segments = tool.ruler_segments();
    assert_eq!(segments[1].b, Vec3::new(7.0, 0.0, 0.0));
    assert_eq!(segments[2].b, Vec3::new(3.0, 0.0, 0.0));
    assert!(tool.begin_ruler_drag(RulerAnchorRef {
        ruler_index: 0,
        endpoint: RulerEndpoint::B,
    }));
    tool.update_ruler_drag(Vec3::new(10.0, 10.0, 0.0));
    let moved = tool.ruler_segments();
    assert!(
        (moved[1].a - moved[1].b)
            .dot(Vec3::new(10.0, 10.0, 0.0))
            .abs()
            < 1.0e-4
    );
    assert!(moved[2].b.distance(Vec3::new(3.0, 3.0, 0.0)) < 1.0e-5);
}

#[test]
fn menu_entries_are_greyed_during_an_edit_session_or_empty_scene() {
    assert!(measure_menu_enabled(true, false));
    assert!(!measure_menu_enabled(true, true));
    assert!(!measure_menu_enabled(false, false));
}

#[test]
fn arming_another_mode_drops_only_the_pending_pair() {
    let mut tool = MeasureTool::default();
    tool.arm(MeasureMode::Ruler);
    tool.place_ruler_point(Vec3::ZERO);
    tool.place_ruler_point(Vec3::X);
    tool.place_ruler_point(Vec3::Y);
    tool.arm(MeasureMode::Thickness);
    assert_eq!(tool.mode(), Some(MeasureMode::Thickness));
    assert!(tool.pending_anchor().is_none());
    assert_eq!(tool.ruler_count(), 1);
}

#[test]
fn non_finite_drag_targets_are_refused() {
    let mut tool = MeasureTool::default();
    tool.arm(MeasureMode::Ruler);
    tool.place_ruler_point(Vec3::ZERO);
    tool.place_ruler_point(Vec3::X * 2.0);
    let before = tool.ruler_segment(0).expect("completed ruler");
    assert!(tool.begin_ruler_drag(RulerAnchorRef {
        ruler_index: 0,
        endpoint: RulerEndpoint::B,
    }));
    assert_eq!(tool.update_ruler_drag(Vec3::NAN), None);
    assert_eq!(tool.update_ruler_drag(Vec3::INFINITY), None);
    assert_eq!(tool.ruler_segment(0), Some(before));
    tool.place_ruler_point(Vec3::new(3.0, 4.0, 0.0));
    tool.place_on_line(0, LinePlacement::Perpendicular);
    let on_line = tool.ruler_segment(1).expect("second ruler");
    assert!(tool.begin_ruler_drag(RulerAnchorRef {
        ruler_index: 1,
        endpoint: RulerEndpoint::B,
    }));
    assert_eq!(tool.update_line_end_drag(LinePlacement::At(f32::NAN)), None);
    assert_eq!(tool.ruler_segment(1), Some(on_line));
}

#[test]
fn non_finite_thickness_probes_are_refused() {
    let mut tool = MeasureTool::default();
    tool.arm(MeasureMode::Thickness);
    tool.set_probe(ThicknessProbe {
        entry: Vec3::NAN,
        reading: ThicknessReading::Open,
    });
    assert!(tool.probe().is_none());
    tool.set_probe(ThicknessProbe {
        entry: Vec3::ZERO,
        reading: ThicknessReading::Wall {
            exit: Vec3::X,
            thickness_mm: f32::INFINITY,
        },
    });
    assert!(tool.probe().is_none());
    tool.set_probe(ThicknessProbe {
        entry: Vec3::ZERO,
        reading: ThicknessReading::Wall {
            exit: Vec3::X,
            thickness_mm: 1.0,
        },
    });
    assert!(tool.probe().is_some());
}
