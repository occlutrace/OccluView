use egui;

use super::show_information_modal;

fn test_screen() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(500.0, 384.0))
}

fn pointer_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn popup_rect(ctx: &egui::Context, id: egui::Id) -> Result<egui::Rect, String> {
    ctx.memory(|memory| memory.area_rect(id))
        .ok_or_else(|| format!("the production popup {id:?} should render"))
}

fn responsive_information_modal_frame(
    ctx: &egui::Context,
    screen: egui::Rect,
) -> Result<egui::Rect, String> {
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
            screen_rect: Some(test_screen()),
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
fn information_modal_shrinks_to_the_current_content_rect_after_resize() -> Result<(), String> {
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
fn audit_ui_136_1_height_only_shrink_keeps_the_modal_inside_the_bounds() -> Result<(), String> {
    let ctx = egui::Context::default();
    let wide_screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0));
    let short_screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 240.0));

    let _ = responsive_information_modal_frame(&ctx, wide_screen)?;
    let _ = responsive_information_modal_frame(&ctx, wide_screen)?;
    let _ = responsive_information_modal_frame(&ctx, short_screen)?;
    let rect = responsive_information_modal_frame(&ctx, short_screen)?;
    let bounds = short_screen.shrink(16.0);

    assert!(
        bounds.contains_rect(rect),
        "information modal {rect:?} escaped the current content bounds {bounds:?}"
    );
    Ok(())
}

#[test]
fn scrollable_information_modal_stays_near_its_declared_size() -> Result<(), String> {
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

fn modal_escape_frame(ctx: &egui::Context, events: Vec<egui::Event>) -> (bool, bool) {
    let input = egui::RawInput {
        screen_rect: Some(test_screen()),
        events,
        ..Default::default()
    };
    let mut lower_should_close = false;
    let mut upper_should_close = false;
    ctx.run_ui(input, |ui| {
        lower_should_close = show_information_modal(
            ui.ctx(),
            egui::Id::new("lower-modal-escape-contract"),
            egui::vec2(120.0, 72.0),
            "Close",
            |ui| {
                ui.set_min_size(egui::vec2(120.0, 72.0));
            },
        )
        .should_close();
        upper_should_close = show_information_modal(
            ui.ctx(),
            egui::Id::new("upper-modal-escape-contract"),
            egui::vec2(160.0, 96.0),
            "Close",
            |ui| {
                ui.set_min_size(egui::vec2(160.0, 96.0));
            },
        )
        .should_close();
    })
    .drop_without_applying_deltas();
    (lower_should_close, upper_should_close)
}

#[test]
fn modal_response_assigns_escape_to_the_topmost_dialog() {
    let ctx = egui::Context::default();
    assert_eq!(modal_escape_frame(&ctx, Vec::new()), (false, false));

    let (lower_should_close, upper_should_close) = modal_escape_frame(
        &ctx,
        vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert!(
        !lower_should_close,
        "Escape must not reach a dialog behind the topmost modal"
    );
    assert!(
        upper_should_close,
        "Escape must close the topmost modal through ModalResponse::should_close"
    );
}

#[test]
fn the_first_tab_in_a_dialog_reaches_its_first_control() {
    let ctx = egui::Context::default();
    let id = egui::Id::new("information-modal-tab-order");
    let mut button = None;
    let mut frame = |events: Vec<egui::Event>| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(test_screen()),
                focused: true,
                events,
                ..Default::default()
            },
            |ui| {
                show_information_modal(ui.ctx(), id, egui::vec2(300.0, 200.0), "Close", |ui| {
                    button = Some(ui.button("OK").id);
                });
            },
        );
        output.textures_delta.clear();
    };
    // The first frames of an area only measure it.
    frame(Vec::new());
    frame(Vec::new());

    frame(vec![egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }]);

    assert!(button.is_some(), "the dialog must render");
    assert_eq!(
        ctx.memory(egui::Memory::focused),
        button,
        "a Tab stop with no focus mark sits before the first control"
    );
}
