use super::*;
use crate::app::information_dialog::InformationDialog;
use crate::app::settings::about::ABOUT_DIALOG_ID;

#[test]
fn about_modal_does_not_cycle_through_repeated_sizing_passes() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    let mut app = OccluViewApp::new_for_tests(ctx.clone());
    app.ui.information_dialog = InformationDialog::About;
    let mut rects = Vec::new();

    for _ in 0..12 {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let Some(mut scene) = app.active_context() else {
                    panic!("live test scene missing");
                };
                scene.show_about_dialog(ui.ctx());
            },
        )
        .drop_without_applying_deltas();
        rects.push(popup_rect(&ctx, egui::Id::new(ABOUT_DIALOG_ID))?);
    }

    let stable_tail = &rects[6..];
    assert!(
        stable_tail.windows(2).all(|pair| {
            (pair[0].size() - pair[1].size()).length() < 0.1
                && (pair[0].center() - pair[1].center()).length() < 0.1
        }),
        "About modal kept changing size/position: {stable_tail:?}"
    );
    Ok(())
}
