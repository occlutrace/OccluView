use super::*;
use crate::app::settings::about::centered_about_row;

#[test]
fn modal_response_closes_on_a_backdrop_click() {
    let ctx = egui::Context::default();
    assert!(!run_modal_frame(&ctx, Vec::new()).should_close);
    assert!(!run_modal_frame(&ctx, Vec::new()).should_close);

    let backdrop = egui::pos2(4.0, 4.0);
    assert!(
        !run_modal_frame(
            &ctx,
            vec![
                egui::Event::PointerMoved(backdrop),
                pointer_button(backdrop, true),
            ],
        )
        .should_close
    );
    let release = run_modal_frame(
        &ctx,
        vec![
            egui::Event::PointerMoved(backdrop),
            pointer_button(backdrop, false),
        ],
    );
    assert!(
        release.backdrop_clicked,
        "the raw click should reach the modal backdrop"
    );
    assert!(release.should_close);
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
    let id = egui::Id::new("information-modal-about-stability-contract");
    let mut rects = Vec::new();

    for _ in 0..12 {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                show_information_modal(ui.ctx(), id, egui::vec2(320.0, 240.0), "Close", |ui| {
                    ui.set_width(304.0_f32.min(ui.available_width()));
                    ui.vertical_centered(|ui| {
                        ui.label("OccluView");
                        ui.label("Mesh Repair · Mesh Editing for dental CAD");
                        ui.label("Version 1.1.1");
                    });
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(4.0);
                    centered_about_row(ui, 270.0, |ui| {
                        ui.label("Website");
                        ui.label("Source");
                    });
                    ui.add_space(2.0);
                    centered_about_row(ui, 270.0, |ui| {
                        ui.label("Third-party licenses");
                    });
                    ui.add_space(2.0);
                    centered_about_row(ui, 146.0, |ui| {
                        ui.label("Apache License 2.0");
                    });
                });
            },
        )
        .drop_without_applying_deltas();
        rects.push(popup_rect(&ctx, id)?);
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
