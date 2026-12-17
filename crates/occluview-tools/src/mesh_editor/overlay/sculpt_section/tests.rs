use super::*;

#[test]
fn sculpt_slider_uses_the_full_panel_width() {
    assert!((sculpt_slider_width(212.0) - 212.0).abs() < f32::EPSILON);
    assert!(sculpt_slider_width(0.0).abs() < f32::EPSILON);
}

#[test]
fn sculpt_slider_widget_really_uses_the_full_panel_width() {
    let mut value = 0.75;
    let mut slider_rect = egui::Rect::NOTHING;
    egui::__run_test_ui(|ui| {
        ui.set_width(212.0);
        slider_rect = sculpt_slider_row(
            ui,
            true,
            SculptSliderControl {
                label: "Size",
                value: &mut value,
                value_label: "0.75 mm".to_string(),
                range: 0.25..=4.0,
                step: 0.05,
                tooltip: "Size",
            },
        )
        .rect;
    });
    assert!(
        (slider_rect.width() - 212.0).abs() < 0.01,
        "visible sculpt rail is {} px, expected the full 212 px panel",
        slider_rect.width()
    );
}
