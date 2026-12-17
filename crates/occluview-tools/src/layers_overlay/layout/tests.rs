use super::*;

fn assert_near(left: f32, right: f32) {
    assert!(
        (left - right).abs() < f32::EPSILON,
        "left={left}, right={right}"
    );
}

#[test]
fn layer_overlay_stays_inside_viewport_corner() {
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1200.0, 800.0));

    let rect = layer_overlay_rect(viewport, 4);

    assert_near(rect.left(), 14.0);
    assert_near(rect.top(), 14.0);
    assert!(rect.width() <= 300.0);
    assert!(rect.height() <= 420.0);
    assert!(viewport.contains_rect(rect));
}

#[test]
fn layer_overlay_reserves_room_for_the_opacity_control_and_readable_name() {
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    let rect = layer_overlay_rect(viewport, 2);
    let inner = rect.width() - 20.0;
    assert!(
        layer_name_width(inner) >= 80.0,
        "the row must fit its controls and a readable name: {rect:?}"
    );
}

#[test]
fn the_panel_wants_one_row_per_layer_without_scrolling() {
    assert_near(
        layer_overlay_desired_height(1),
        LAYER_OVERLAY_CHROME_HEIGHT_PX + LAYER_ROW_HEIGHT_PX,
    );
    assert_near(
        layer_overlay_desired_height(0),
        layer_overlay_desired_height(1),
    );
    assert_near(
        layer_overlay_desired_height(30),
        LAYER_OVERLAY_CHROME_HEIGHT_PX + LAYER_ROW_HEIGHT_PX * 30.0,
    );
}

#[test]
fn a_tall_viewport_shows_every_layer_without_a_cap() {
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1200.0, 1100.0));

    let rect = layer_overlay_rect(viewport, 30);

    assert_near(rect.height(), layer_overlay_desired_height(30));
    assert!(viewport.contains_rect(rect));
}

#[test]
fn a_short_viewport_caps_the_panel_above_the_bottom_band() {
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1200.0, 500.0));

    let rect = layer_overlay_rect(viewport, 30);

    assert_near(
        rect.height(),
        500.0 - LAYER_OVERLAY_TOP_OFFSET_PX - LAYER_OVERLAY_BOTTOM_RESERVE_PX,
    );
    assert!(viewport.contains_rect(rect));
}

#[test]
fn collapsed_panel_keeps_only_the_chrome_height() {
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));

    let rect = layer_overlay_rect_for_state(viewport, 30, false);

    assert_near(rect.height(), LAYER_OVERLAY_CHROME_HEIGHT_PX);
    assert!(viewport.contains_rect(rect));
}

#[test]
fn a_tiny_viewport_keeps_the_panel_inside_instead_of_honoring_the_floors() {
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(120.0, 60.0));

    let rect = layer_overlay_rect(viewport, 30);

    assert!(viewport.contains_rect(rect));

    let smaller = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(8.0, 8.0));
    let small_rect = layer_overlay_rect(smaller, 30);
    assert!(smaller.contains_rect(small_rect));
}

#[test]
fn the_name_column_takes_what_the_controls_leave() {
    for row_width in [
        120.0,
        216.0,
        260.0,
        280.0,
        320.0,
        LAYER_ROW_CONTROL_WIDTH_PX - 20.0,
    ] {
        let name = layer_name_width(row_width);
        let expected = (row_width - LAYER_ROW_CONTROL_WIDTH_PX).max(0.0);
        assert_near(name, expected);
    }
    let narrow_viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 720.0));
    let narrowest_row = layer_overlay_rect(narrow_viewport, 2).width() - 20.0;
    assert!(
        layer_name_width(narrowest_row) >= 80.0,
        "the controls take {LAYER_ROW_CONTROL_WIDTH_PX} px and leave \
         {} px for the layer name in the narrowest panel",
        layer_name_width(narrowest_row)
    );
}

#[test]
fn layer_row_action_controls_are_symmetric_and_have_breathing_room() {
    let eye_width = std::hint::black_box(LAYER_ROW_EYE_WIDTH_PX);
    let tint_width = std::hint::black_box(LAYER_ROW_TINT_WIDTH_PX);
    let remove_width = std::hint::black_box(LAYER_ROW_REMOVE_WIDTH_PX);
    assert!(
        (tint_width - remove_width).abs() <= f32::EPSILON
            && (tint_width - eye_width).abs() <= f32::EPSILON,
        "eye, tint swatch, and remove action should sit in symmetric fixed columns"
    );
    let row_gap = std::hint::black_box(LAYER_ROW_GAP_PX);
    assert!(
        row_gap >= 6.0,
        "compact rows still need enough horizontal air between controls"
    );
    let action_gap = std::hint::black_box(LAYER_ROW_REMOVE_GAP_PX);
    assert!(
        action_gap >= 4.0,
        "remove action needs a distinct gap from the tint swatch"
    );
}

#[test]
fn a_wide_viewport_caps_the_panel_at_its_maximum_width() {
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(4000.0, 800.0));

    let rect = layer_overlay_rect(viewport, 2);

    assert_near(rect.width(), 320.0);
    assert!(viewport.contains_rect(rect));
}
