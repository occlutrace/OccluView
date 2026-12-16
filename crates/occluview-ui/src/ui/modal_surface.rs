//! Centered modal card for product-information and result dialogs.

use egui;

use crate::ui::theme::{self, metrics};

const BACKDROP_ALPHA: u8 = 88;

/// Inner margin of a standard modal in points.
const STANDARD_MODAL_MARGIN: i8 = 20;
/// Inner margin of a compact modal in points.
const COMPACT_MODAL_MARGIN: i8 = 12;

#[derive(Clone, Copy)]
struct ModalShape {
    default_size: egui::Vec2,
    margin: i8,
}

/// Show a centered modal card over a clickable backdrop and return its response.
pub fn show_information_modal<T>(
    ctx: &egui::Context,
    id: egui::Id,
    default_size: egui::Vec2,
    close_label: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> T,
) -> egui::ModalResponse<T> {
    show_information_modal_with_margin(
        ctx,
        id,
        ModalShape {
            default_size,
            margin: STANDARD_MODAL_MARGIN,
        },
        close_label,
        add_contents,
    )
}

/// Show a compact centered modal card with a smaller inner margin.
pub fn show_compact_information_modal<T>(
    ctx: &egui::Context,
    id: egui::Id,
    default_size: egui::Vec2,
    close_label: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> T,
) -> egui::ModalResponse<T> {
    show_information_modal_with_margin(
        ctx,
        id,
        ModalShape {
            default_size,
            margin: COMPACT_MODAL_MARGIN,
        },
        close_label,
        add_contents,
    )
}

fn show_information_modal_with_margin<T>(
    ctx: &egui::Context,
    id: egui::Id,
    shape: ModalShape,
    close_label: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> T,
) -> egui::ModalResponse<T> {
    let viewport = ctx.content_rect();
    let bounds = viewport.shrink(metrics::DIALOG_VIEWPORT_MARGIN_PX);
    let theme = theme::ThemeTokens::from_context(ctx);
    let frame = theme::window_frame(theme).inner_margin(egui::Margin::same(shape.margin));
    let frame_margin = frame.total_margin().sum();
    let preferred_size = shape.default_size.min(bounds.size());
    let modal_layer = egui::LayerId::new(egui::Order::Foreground, id);
    let is_top_modal = ctx.memory_mut(|memory| {
        memory.set_modal_layer(modal_layer);
        memory.top_modal_layer() == Some(modal_layer)
    });
    let any_popup_open = egui::Popup::is_any_open(ctx);

    let backdrop_response = modal_backdrop(ctx, id, viewport, close_label);

    // A cached area wider than the preferred card needs one sizing pass to shrink.
    let needs_sizing_pass = ctx.memory(|memory| {
        memory
            .area_rect(id)
            .is_some_and(|rect| rect.width() > preferred_size.x + metrics::SPACE_SMALL_PX)
    });

    let mut area = egui::Area::new(id)
        .kind(egui::UiKind::Modal)
        .default_size(preferred_size)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .order(egui::Order::Foreground)
        .sense(egui::Sense::hover())
        .interactable(true)
        .movable(false)
        .constrain_to(bounds)
        .layout(egui::Layout::top_down(egui::Align::Min));
    if needs_sizing_pass {
        area = area.sizing_pass(true);
    }

    let card = area.show(ctx, |ui| {
        ui.scope_builder(
            egui::UiBuilder::new().sense(egui::Sense::click_and_drag()),
            |ui| {
                frame
                    .show(ui, |ui| {
                        // Window surface, so labels use theme ink, not button ink.
                        ui.visuals_mut().override_text_color = Some(theme.text());
                        ui.set_width((preferred_size.x - frame_margin.x).max(0.0));
                        ui.spacing_mut().item_spacing =
                            egui::vec2(metrics::SPACE_LARGE_PX, metrics::SPACE_LARGE_PX);
                        ui.style_mut().interaction.selectable_labels = false;
                        ui.style_mut().interaction.multi_widget_text_select = false;
                        add_contents(ui)
                    })
                    .inner
            },
        )
        .inner
    });

    egui::ModalResponse {
        response: card.response,
        backdrop_response,
        inner: card.inner,
        is_top_modal,
        any_popup_open,
    }
}

/// Clickable backdrop behind the modal card; clicking it requests dismissal.
fn modal_backdrop(
    ctx: &egui::Context,
    id: egui::Id,
    viewport: egui::Rect,
    close_label: &str,
) -> egui::Response {
    let backdrop_id = id.with("backdrop");
    let backdrop_response = egui::Area::new(backdrop_id)
        .order(egui::Order::Foreground)
        .fixed_pos(viewport.min)
        .default_size(viewport.size())
        .constrain_to(viewport)
        .movable(false)
        .interactable(true)
        .sense(egui::Sense::hover())
        .show(ctx, |ui| {
            let mut backdrop = ui.new_child(
                egui::UiBuilder::new()
                    .sense(egui::Sense::click_and_drag())
                    .max_rect(viewport),
            );
            backdrop.set_min_size(viewport.size());
            ui.painter().rect_filled(
                viewport,
                0.0,
                egui::Color32::from_black_alpha(BACKDROP_ALPHA),
            );
            backdrop.response()
        })
        .inner;
    crate::ui::accessibility::button(&backdrop_response, close_label, true, None);
    backdrop_response
}

/// Whether a dialog should close from an explicit close request or Escape,
/// ignoring clicks on the backdrop that block the controls behind it.
pub fn explicit_dismiss<T>(modal: &egui::ModalResponse<T>, ctx: &egui::Context) -> bool {
    let escape = modal.is_top_modal
        && !modal.any_popup_open
        && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    modal.response.should_close() || escape
}

#[cfg(test)]
mod tests {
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

    fn popup_rect(ctx: &egui::Context, id: egui::Id) -> anyhow::Result<egui::Rect> {
        ctx.memory(|memory| memory.area_rect(id))
            .ok_or_else(|| anyhow::anyhow!("the production popup {id:?} should render"))
    }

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
}
