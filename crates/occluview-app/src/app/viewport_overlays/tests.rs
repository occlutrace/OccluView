use super::*;

#[test]
fn file_hover_keeps_drop_cursor_without_painting_a_viewport_frame() {
    let ctx = egui::Context::default();
    let output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            hovered_files: vec![egui::HoveredFile::default()],
            ..Default::default()
        },
        |ui| {
            let ctx = ui.ctx().clone();
            set_drop_hover_cursor(&ctx);
        },
    );

    let cursor_icon = output.platform_output.cursor_icon;
    let paints_viewport_frame = output
        .shapes
        .iter()
        .any(|clipped| matches!(clipped.shape, egui::epaint::Shape::Rect(_)));
    output.drop_without_applying_deltas();

    assert_eq!(
        cursor_icon,
        egui::CursorIcon::Copy,
        "file hover must still advertise an open/drop action"
    );
    assert!(
        !paints_viewport_frame,
        "file hover must not paint a border around the whole viewport"
    );
}
