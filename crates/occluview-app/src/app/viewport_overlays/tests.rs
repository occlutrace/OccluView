use super::*;
use crate::app::OccluViewApp;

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

#[test]
fn file_hover_cursor_survives_the_empty_state() {
    let ctx = egui::Context::default();
    let mut app = OccluViewApp::new_for_tests(ctx.clone());
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let pointer = egui::pos2(400.0, 300.0);
    let id = egui::Id::new("file-hover-empty-state");
    // As the app styles itself; a selectable label would claim the cursor.
    ctx.all_styles_mut(|style| style.interaction.selectable_labels = false);
    for events in [
        vec![egui::Event::PointerMoved(pointer)],
        vec![egui::Event::PointerMoved(pointer)],
    ] {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                focused: true,
                events,
                ..Default::default()
            },
            |ui| {
                let response = ui.interact(viewport, id, egui::Sense::click());
                let frame_ctx = ui.ctx().clone();
                if let Some(mut scene) = app.active_context() {
                    scene.show_empty_state(ui, &response, &frame_ctx);
                }
            },
        )
        .drop_without_applying_deltas();
    }
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            focused: true,
            hovered_files: vec![egui::HoveredFile::default()],
            ..Default::default()
        },
        |ui| {
            let frame_ctx = ui.ctx().clone();
            set_drop_hover_cursor(&frame_ctx);
            let response = ui.interact(viewport, id, egui::Sense::click());
            if let Some(mut scene) = app.active_context() {
                scene.show_empty_state(ui, &response, &frame_ctx);
            }
        },
    );
    output.textures_delta.clear();
    let cursor_icon = output.platform_output.cursor_icon;
    output.drop_without_applying_deltas();
    assert_eq!(
        cursor_icon,
        egui::CursorIcon::Copy,
        "a hovered file must keep the drop cursor over the empty state"
    );
}
