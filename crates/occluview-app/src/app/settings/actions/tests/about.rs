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

fn about_frame(
    ctx: &egui::Context,
    app: &mut OccluViewApp,
    screen: egui::Rect,
) -> egui::FullOutput {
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
}

#[test]
fn about_dialog_fits_a_narrow_screen() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320.0, 480.0));
    let mut app = OccluViewApp::new_for_tests(ctx.clone());
    app.ui.information_dialog = InformationDialog::About;
    for _ in 0..4 {
        about_frame(&ctx, &mut app, screen).drop_without_applying_deltas();
    }

    let rect = popup_rect(&ctx, egui::Id::new(ABOUT_DIALOG_ID))?;
    let bounds = screen.shrink(16.0);
    assert!(
        bounds.contains_rect(rect),
        "About dialog {rect:?} escaped the content bounds {bounds:?}"
    );
    Ok(())
}

#[test]
fn about_license_line_is_centered() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    let mut app = OccluViewApp::new_for_tests(ctx.clone());
    app.ui
        .locale
        .set_preference(UiLanguagePreference::Explicit("de"));
    app.ui.information_dialog = InformationDialog::About;
    for _ in 0..8 {
        about_frame(&ctx, &mut app, screen).drop_without_applying_deltas();
    }
    let mut output = about_frame(&ctx, &mut app, screen);
    output.textures_delta.clear();

    let modal = popup_rect(&ctx, egui::Id::new(ABOUT_DIALOG_ID))?;
    let license = output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(text) if text.galley.text() == "Apache License 2.0" => {
                Some(text.visual_bounding_rect())
            }
            _ => None,
        })
        .ok_or_else(|| anyhow::anyhow!("the About license label should render"))?;
    assert!(
        (license.center().x - modal.center().x).abs() <= 2.0,
        "About footer content center {:.1} is not the card center {:.1}",
        license.center().x,
        modal.center().x
    );
    Ok(())
}
