use super::*;

#[test]
fn focused_close_control_paints_an_accent_focus_ring() {
    let ctx = egui::Context::default();
    let locale = crate::i18n::LocaleManager::for_tests();
    let mut request = ContactBarRequest::default();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(120.0, 60.0),
            )),
            focused: true,
            events: vec![egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        },
        |ui| {
            paint_close_control(ui, &locale, &mut request);
        },
    );
    output.textures_delta.clear();

    let accent = theme::ThemeTokens::from_context(&ctx).accent();
    assert!(
        output.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => {
                rect.stroke.color == accent
                    && (rect.stroke.width - theme::metrics::FOCUS_STROKE_PX).abs() <= 0.01
                    && rect.stroke_kind == egui::StrokeKind::Inside
            }
            _ => false,
        }),
        "a focused contact close control must paint an accent focus ring inside its rect"
    );
}
