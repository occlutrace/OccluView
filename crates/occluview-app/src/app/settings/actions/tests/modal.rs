use super::*;
use crate::app::information_dialog::InformationDialog;
use crate::app::settings::about::ABOUT_DIALOG_ID;
use crate::ui::modal_surface::show_information_modal;

fn responsive_information_modal_frame(
    ctx: &egui::Context,
    screen: egui::Rect,
) -> anyhow::Result<egui::Rect> {
    let id = egui::Id::new("information-modal-resize-contract");
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| {
            show_information_modal(ui.ctx(), id, egui::vec2(560.0, 420.0), "Close", |ui| {
                ui.set_width(304.0_f32.min(ui.available_width()));
                ui.set_min_height(180.0_f32.min(ui.available_height()));
            });
        },
    )
    .drop_without_applying_deltas();
    popup_rect(ctx, id)
}

fn information_modal_frame(ctx: &egui::Context, events: Vec<egui::Event>) -> bool {
    let id = egui::Id::new("information-modal-backdrop-contract");
    let mut should_close = false;
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(standard_screen()),
            events,
            ..Default::default()
        },
        |ui| {
            let response =
                show_information_modal(ui.ctx(), id, egui::vec2(320.0, 240.0), "Close", |ui| {
                    ui.set_min_size(egui::vec2(160.0, 96.0));
                });
            should_close = response.should_close();
        },
    )
    .drop_without_applying_deltas();
    should_close
}

#[test]
fn modal_response_closes_on_a_backdrop_click() {
    let ctx = egui::Context::default();
    assert!(!information_modal_frame(&ctx, Vec::new()));
    assert!(!information_modal_frame(&ctx, Vec::new()));

    let backdrop = egui::pos2(4.0, 4.0);
    assert!(!information_modal_frame(
        &ctx,
        vec![
            egui::Event::PointerMoved(backdrop),
            pointer_button(backdrop, true),
        ],
    ));
    assert!(
        information_modal_frame(
            &ctx,
            vec![
                egui::Event::PointerMoved(backdrop),
                pointer_button(backdrop, false),
            ],
        ),
        "releasing on the backdrop must close the dialog"
    );
}

#[test]
fn information_modal_shrinks_to_the_current_content_rect_after_resize() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let large_screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0));
    let small_screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(240.0, 180.0));

    let _ = responsive_information_modal_frame(&ctx, large_screen)?;
    let _ = responsive_information_modal_frame(&ctx, large_screen)?;
    let _ = responsive_information_modal_frame(&ctx, small_screen)?;
    let rect = responsive_information_modal_frame(&ctx, small_screen)?;
    let bounds = small_screen.shrink(16.0);

    assert!(
        bounds.contains_rect(rect),
        "information modal {rect:?} escaped the current content bounds {bounds:?}"
    );
    Ok(())
}

#[test]
fn scrollable_information_modal_stays_near_its_declared_size() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
    let id = egui::Id::new("information-modal-scroll-size-contract");

    for _ in 0..2 {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                show_information_modal(ui.ctx(), id, egui::vec2(560.0, 420.0), "Close", |ui| {
                    egui::ScrollArea::both()
                        .auto_shrink([false, false])
                        .show_rows(ui, 14.0, 2_000, |ui, rows| {
                            for row in rows {
                                ui.label(format!("license line {row}"));
                            }
                        });
                });
            },
        )
        .drop_without_applying_deltas();
    }

    let rect = popup_rect(&ctx, id)?;
    assert!(
        rect.width() <= 600.0 && rect.height() <= 460.0,
        "scrollable information modal should not expand to the full screen: {rect:?}"
    );
    Ok(())
}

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
