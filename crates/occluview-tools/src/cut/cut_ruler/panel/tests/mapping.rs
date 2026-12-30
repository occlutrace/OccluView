//! Tests for Section panel placement, slice mapping and ruler measurements.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::many_single_char_names,
    clippy::too_many_arguments,
    reason = "panel tests unwrap fixtures and mirror layout geometry parameters"
)]

use occluview_render::slice_view_basis;

use super::super::*;

fn cam(normal: Vec3, half_extent: f32) -> SliceCam {
    SliceCam {
        focus: Vec3::new(3.0, -2.0, 7.0),
        normal: normal.normalize(),
        half_extent,
    }
}

fn image_rect() -> egui::Rect {
    egui::Rect::from_min_size(egui::pos2(120.0, 340.0), egui::vec2(300.0, 300.0))
}

#[test]
fn section_panel_docks_bottom_right_clear_of_left_chrome() {
    let vp = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1600.0, 900.0));
    let panel = section_panel_rect(vp).unwrap();
    assert!(
        (vp.right() - panel.right() - PANEL_MARGIN_PX).abs() < 0.5,
        "panel right edge should sit one margin from the viewport right: {panel:?}"
    );
    assert!(
        (vp.bottom() - panel.bottom() - theme::metrics::SPACE_XL).abs() < 0.5,
        "panel bottom edge should sit one gap from the viewport bottom: {panel:?}"
    );
    assert!(
        panel.left() > vp.center().x,
        "panel must stay in the right half, clear of the bottom-left chrome: {panel:?}"
    );
    let image = section_image_rect(panel);
    assert!(
        (image.width() - image.height()).abs() < 0.5,
        "image must be square"
    );
    assert!((image.width() - MAX_IMAGE_SIDE_PX).abs() < 0.5);
}

#[test]
fn section_panel_scales_with_a_compact_viewport() {
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0));
    let panel = section_panel_rect(viewport).unwrap();
    let image = section_image_rect(panel);

    assert!(
        image.width() <= 280.5,
        "section image should use at most 40% of the shorter viewport side: {image:?}"
    );
}

#[test]
fn section_panel_never_collides_with_chrome_across_window_sizes() {
    let mut shown = 0usize;
    for w in (320..=2000).step_by(20) {
        for h in (240..=1200).step_by(20) {
            #[allow(
                clippy::cast_precision_loss,
                reason = "Sweep window sizes are small test integers converted to f32."
            )]
            let vp =
                egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(w as f32, h as f32));
            let Some(panel) = section_panel_rect(vp) else {
                continue;
            };
            shown += 1;
            assert!(vp.contains_rect(panel), "{w}x{h}: panel leaves viewport");
            let pill = crate::ui::status_row::status_overlay_rect(vp);
            assert!(
                !panel.intersects(pill),
                "{w}x{h}: panel covers the status pill"
            );
            let gizmo = crate::viewer::axis_gizmo::axis_gizmo_footprint_for(vp, Some(panel));
            assert!(
                vp.contains_rect(gizmo),
                "{w}x{h}: axis triad leaves the viewport"
            );
            assert!(
                !gizmo.intersects(panel),
                "{w}x{h}: axis triad overlaps the panel"
            );
            let image = section_image_rect(panel);
            assert!(
                image.width() >= MIN_IMAGE_SIDE_PX - 0.5,
                "{w}x{h}: unreadable panel should have hidden instead"
            );
        }
    }
    assert!(shown > 100, "sweep too weak: only {shown} shown panels");
}

#[test]
fn panel_world_round_trips_to_the_same_pixel() {
    let map = SlicePlaneMap::new(cam(Vec3::X, 8.0), image_rect());
    for pos in [
        egui::pos2(120.0, 340.0),
        egui::pos2(270.0, 490.0),
        egui::pos2(400.0, 620.0),
        egui::pos2(180.0, 610.0),
    ] {
        let world = map.panel_to_world(pos);
        let back = map.world_to_panel(world);
        assert!(
            (back - pos).length() < 1e-2,
            "round-trip drifted: {pos:?} -> {back:?}"
        );
    }
}

#[test]
fn pixel_span_measures_the_exact_ground_truth_mm() {
    let c = cam(Vec3::new(1.0, 0.3, -0.2), 8.0);
    let rect = image_rect();
    let map = SlicePlaneMap::new(c, rect);
    let center = rect.center();
    let p0 = egui::pos2(center.x - 45.0, center.y + 60.0);
    let p1 = egui::pos2(center.x + 45.0, center.y - 60.0);
    let mut ruler = CutRuler::default();
    ruler.place(map.panel_to_world(p0), c);
    ruler.place(map.panel_to_world(p1), c);
    let measured = ruler.distance_mm().unwrap();
    assert!(
        (measured - 8.00).abs() < 1e-4,
        "expected 8.00 mm, measured {measured}"
    );
}

#[test]
fn two_points_730_mm_apart_read_back_730() {
    let c = cam(Vec3::new(0.6, 0.7, 0.4), 6.0);
    let (right, up) = slice_view_basis(c.normal);
    let a = c.focus + right * 1.5;
    let dir = (right * 0.6 + up * 0.8).normalize();
    let b = a + dir * 7.30;
    let mut ruler = CutRuler::default();
    ruler.place(a, c);
    ruler.place(b, c);
    let measured = ruler.distance_mm().unwrap();
    assert!((measured - 7.30).abs() < 1e-4, "measured {measured}");
    assert_eq!(format!("{measured:.2}"), "7.30");
}

#[test]
fn a_pure_zoom_keeps_the_measurement() {
    let placed = cam(Vec3::new(1.0, 0.2, 0.0), 8.0);
    let map = SlicePlaneMap::new(placed, image_rect());
    let mut ruler = CutRuler::default();
    ruler.place(map.panel_to_world(egui::pos2(200.0, 420.0)), placed);
    ruler.place(map.panel_to_world(egui::pos2(360.0, 520.0)), placed);
    let before = ruler.distance_mm().unwrap();

    let zoomed = SliceCam {
        half_extent: 3.5,
        ..placed
    };
    ruler.sync_plane(zoomed);
    assert_eq!(ruler.anchors().len(), 2, "zoom must not drop the ruler");
    let after = ruler.distance_mm().unwrap();
    assert!(
        (before - after).abs() < 1e-4,
        "zoom changed the measured mm: {before} -> {after}"
    );
}

#[test]
fn changing_the_plane_clears_the_measurement() {
    let placed = cam(Vec3::X, 8.0);
    let map = SlicePlaneMap::new(placed, image_rect());
    let mut ruler = CutRuler::default();
    ruler.place(map.panel_to_world(egui::pos2(200.0, 420.0)), placed);
    ruler.place(map.panel_to_world(egui::pos2(360.0, 520.0)), placed);
    assert!(ruler.distance_mm().is_some());

    ruler.sync_plane(cam(Vec3::new(1.0, 0.5, 0.0), 8.0));
    assert!(ruler.anchors().is_empty(), "tilt must clear the ruler");

    ruler.place(map.panel_to_world(egui::pos2(210.0, 430.0)), placed);
    let pushed = SliceCam {
        focus: placed.focus + Vec3::X * 4.0,
        ..placed
    };
    ruler.sync_plane(pushed);
    assert!(ruler.anchors().is_empty(), "push/pull must clear the ruler");
}

#[test]
fn zoom_at_cursor_keeps_the_section_point_under_the_pointer_fixed() {
    let c = cam(Vec3::new(1.0, 0.3, -0.2), 8.0);
    let rect = image_rect();
    let map0 = SlicePlaneMap::new(c, rect);
    let cursor = egui::pos2(rect.left() + 210.0, rect.top() + 90.0);
    let world_under_cursor = map0.panel_to_world(cursor);

    for half_ratio in [0.5_f32, 0.8, 1.25, 2.0] {
        let (new_focus, new_half) =
            SlicePlaneMap::zoom_focus_at_cursor_with_basis(crate::cut::cut_ruler::CursorZoom {
                focus: c.focus,
                half_extent: c.half_extent,
                image_rect: rect,
                cursor,
                half_ratio,
                basis: SliceBasis::from_normal(c.normal),
            });
        let n = c.normal.normalize();
        assert!(
            (n.dot(new_focus) - n.dot(c.focus)).abs() < 1e-3,
            "zoom moved the focus off the section plane (ratio {half_ratio})"
        );
        let zoomed = SliceCam {
            focus: new_focus,
            half_extent: new_half,
            ..c
        };
        let map1 = SlicePlaneMap::new(zoomed, rect);
        let back = map1.world_to_panel(world_under_cursor);
        assert!(
            (back - cursor).length() < 1e-1,
            "point under cursor drifted for ratio {half_ratio}: {cursor:?} -> {back:?}"
        );
        // Full-width span reads 2 * new_half mm.
        let left_mid = egui::pos2(rect.left(), rect.center().y);
        let right_mid = egui::pos2(rect.right(), rect.center().y);
        let span = SlicePlaneMap::distance_mm(
            map1.panel_to_world(left_mid),
            map1.panel_to_world(right_mid),
        );
        assert!(
            (span - f64::from(2.0 * new_half)).abs() < 1e-2,
            "mm-per-pixel drifted after zoom (ratio {half_ratio}): span {span}"
        );
    }
}

#[test]
fn a_third_click_starts_a_new_measurement() {
    let c = cam(Vec3::X, 8.0);
    let map = SlicePlaneMap::new(c, image_rect());
    let mut ruler = CutRuler::default();
    ruler.place(map.panel_to_world(egui::pos2(200.0, 420.0)), c);
    ruler.place(map.panel_to_world(egui::pos2(360.0, 520.0)), c);
    ruler.place(map.panel_to_world(egui::pos2(300.0, 400.0)), c);
    assert_eq!(ruler.anchors().len(), 1, "third click restarts the ruler");
    assert!(ruler.distance_mm().is_none());
}

#[test]
fn pan_moves_the_world_point_with_the_cursor_and_stays_in_plane() {
    let c = cam(Vec3::new(1.0, 0.3, -0.2), 8.0);
    let rect = image_rect();
    let map = SlicePlaneMap::new(c, rect);
    let cursor = egui::pos2(rect.left() + 210.0, rect.top() + 90.0);
    let grabbed = map.panel_to_world(cursor);
    for delta in [
        egui::vec2(30.0, -12.0),
        egui::vec2(-50.0, 40.0),
        egui::vec2(0.0, 0.0),
    ] {
        let pan = map.pan_delta_for_drag(cursor + delta, delta);
        let n = c.normal.normalize();
        assert!(n.dot(pan).abs() < 1e-4, "pan left the section plane: {pan}");
        let panned = SliceCam {
            focus: c.focus + pan,
            ..c
        };
        let map2 = SlicePlaneMap::new(panned, rect);
        let back = map2.world_to_panel(grabbed);
        assert!(
            (back - (cursor + delta)).length() < 1e-1,
            "grabbed point drifted off the cursor for delta {delta:?}: {back:?}"
        );
    }
}

#[test]
fn pan_leaves_the_measured_distance_unchanged() {
    let c = cam(Vec3::new(0.4, 0.7, 0.5), 9.0);
    let rect = image_rect();
    let map = SlicePlaneMap::new(c, rect);
    let mut ruler = CutRuler::default();
    ruler.place(
        map.panel_to_world(egui::pos2(rect.left() + 80.0, rect.top() + 100.0)),
        c,
    );
    ruler.place(
        map.panel_to_world(egui::pos2(rect.left() + 220.0, rect.top() + 190.0)),
        c,
    );
    let before = ruler.distance_mm().unwrap();

    let pan = map.pan_delta_for_drag(
        egui::pos2(rect.center().x + 40.0, rect.center().y),
        egui::vec2(40.0, 0.0),
    );
    let panned = SliceCam {
        focus: c.focus + pan,
        ..c
    };
    ruler.sync_plane(panned);
    assert_eq!(ruler.anchors().len(), 2, "in-plane pan keeps the section");
    let after = ruler.distance_mm().unwrap();
    assert!(
        (before - after).abs() < 1e-6,
        "pan changed the measured mm: {before} -> {after}"
    );
}

#[test]
fn zoom_at_cursor_holds_after_an_extreme_pan() {
    let c = cam(Vec3::new(1.0, 0.2, -0.3), 8.0);
    let rect = image_rect();
    let (right, up) = slice_view_basis(c.normal);
    let panned = SliceCam {
        focus: c.focus + right * 5000.0 - up * 3000.0,
        ..c
    };
    let map = SlicePlaneMap::new(panned, rect);
    let cursor = egui::pos2(rect.left() + 190.0, rect.top() + 70.0);
    let world_under = map.panel_to_world(cursor);
    for ratio in [0.5_f32, 2.0] {
        let (new_focus, new_half) =
            SlicePlaneMap::zoom_focus_at_cursor_with_basis(crate::cut::cut_ruler::CursorZoom {
                focus: panned.focus,
                half_extent: panned.half_extent,
                image_rect: rect,
                cursor,
                half_ratio: ratio,
                basis: SliceBasis::from_normal(panned.normal),
            });
        let zoomed = SliceCam {
            focus: new_focus,
            half_extent: new_half,
            ..panned
        };
        let back = SlicePlaneMap::new(zoomed, rect).world_to_panel(world_under);
        assert!(
            (back - cursor).length() < 1.0,
            "extreme-pan zoom drifted (ratio {ratio}): {back:?} vs {cursor:?}"
        );
    }
}

#[test]
fn set_thickness_ignores_off_plane_input() {
    let placed = SliceCam {
        focus: Vec3::ZERO,
        normal: Vec3::Z,
        half_extent: 8.0,
    };
    let mut ruler = CutRuler::default();
    let off_plane_entry = Vec3::new(0.0, 0.0, 5.0);
    let off_plane_exit = Vec3::new(2.0, 0.0, 5.0);

    ruler.set_thickness(off_plane_entry, off_plane_exit, 2.0, placed);

    assert_eq!(
        ruler.thickness_probe(),
        None,
        "a wall mark whose entry/exit lie off the section plane must be ignored"
    );
    let on_plane_entry = Vec3::new(0.0, 0.0, 0.0);
    let on_plane_exit = Vec3::new(2.0, 0.0, 0.0);
    ruler.set_thickness(on_plane_entry, on_plane_exit, 2.0, placed);
    assert!(
        ruler.thickness_probe().is_some(),
        "a mark on the section plane must still be stored"
    );
}

#[test]
fn invalid_points_or_cameras_cannot_corrupt_the_ruler() {
    let valid = cam(Vec3::Z, 8.0);
    let mut ruler = CutRuler::default();
    ruler.place(Vec3::ZERO, valid);
    ruler.place(Vec3::X, valid);
    let before = ruler.distance_mm();
    ruler.place(Vec3::NAN, valid);
    assert_eq!(ruler.anchors().len(), 2);
    assert_eq!(ruler.distance_mm(), before);

    let entry = valid.focus;
    let exit = valid.focus + Vec3::Y;
    ruler.set_thickness(entry, exit, 2.0, valid);
    ruler.set_thickness(entry, exit, f32::NAN, valid);
    ruler.set_thickness(entry, Vec3::NAN, 2.0, valid);
    assert_eq!(ruler.thickness_reading_mm(), Some(2.0));

    let broken = SliceCam {
        focus: Vec3::NAN,
        ..valid
    };
    assert!(broken.try_plane_signature().is_none());
    ruler.sync_plane(broken);
    assert!(ruler.thickness_probe().is_none());
    assert!(ruler.anchors().is_empty());
}

#[test]
fn audit_tools_118_1_zoom_clamps_the_returned_half_extent_to_the_map_minimum() {
    let c = cam(Vec3::new(1.0, 0.3, -0.2), 0.1);
    let rect = image_rect();
    let map0 = SlicePlaneMap::new(c, rect);
    let cursor = egui::pos2(rect.left() + 210.0, rect.top() + 90.0);
    let world_under_cursor = map0.panel_to_world(cursor);
    let (new_focus, new_half) =
        SlicePlaneMap::zoom_focus_at_cursor_with_basis(crate::cut::cut_ruler::CursorZoom {
            focus: c.focus,
            half_extent: c.half_extent,
            image_rect: rect,
            cursor,
            half_ratio: 0.5,
            basis: SliceBasis::from_normal(c.normal),
        });
    assert!(
        new_half >= 0.1_f32,
        "zoom returned half {new_half} mm below the 0.1 mm map minimum"
    );
    let zoomed = SliceCam {
        focus: new_focus,
        half_extent: new_half,
        ..c
    };
    let back = SlicePlaneMap::new(zoomed, rect).world_to_panel(world_under_cursor);
    assert!(
        (back - cursor).length() < 1e-1,
        "point under cursor drifted: {cursor:?} -> {back:?}"
    );
}
