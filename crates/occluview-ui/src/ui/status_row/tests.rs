use super::*;

fn assert_near(left: f32, right: f32) {
    assert!(
        (left - right).abs() < f32::EPSILON,
        "left={left}, right={right}"
    );
}

#[test]
fn status_overlay_is_compact_at_the_bottom_left() {
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1200.0, 800.0));

    let rect = status_overlay_rect(viewport);

    assert_near(rect.left(), 14.0);
    assert_near(rect.bottom(), 786.0);
    assert!(rect.height() <= 22.0);
    assert!(rect.width() <= 360.0);
    assert!(viewport.contains_rect(rect));
}

#[test]
fn status_overlay_uses_the_bottom_margin_across_sizes() {
    for size in [
        egui::vec2(1200.0, 800.0),
        egui::vec2(640.0, 480.0),
        egui::vec2(2000.0, 1100.0),
    ] {
        let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), size);
        let rect = status_overlay_rect(viewport);
        assert_near(rect.bottom(), viewport.bottom() - 14.0);
        assert_near(rect.left(), 14.0);
        assert!(viewport.contains_rect(rect));
    }
}
