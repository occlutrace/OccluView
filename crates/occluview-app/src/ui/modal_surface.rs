//! Centered modal card for product-information and result dialogs.

use eframe::egui;

use crate::ui::ui_theme;

const BACKDROP_ALPHA: u8 = 88;

/// Show a centered modal card over a clickable backdrop and return its response.
pub(crate) fn show_information_modal<T>(
    ctx: &egui::Context,
    id: egui::Id,
    default_size: egui::Vec2,
    close_label: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> T,
) -> egui::ModalResponse<T> {
    let viewport = ctx.content_rect();
    let bounds = viewport.shrink(16.0);
    let frame = ui_theme::window_frame(ui_theme::ThemeTokens::from_context(ctx))
        .inner_margin(egui::Margin::same(20));
    let preferred_size = default_size.min(bounds.size());
    let modal_layer = egui::LayerId::new(egui::Order::Foreground, id);
    let is_top_modal = ctx.memory_mut(|memory| {
        memory.set_modal_layer(modal_layer);
        memory.top_modal_layer() == Some(modal_layer)
    });
    let any_popup_open = egui::Popup::is_any_open(ctx);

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

    // A cached area wider than the preferred card needs one sizing pass to shrink.
    let needs_sizing_pass = ctx.memory(|memory| {
        memory
            .area_rect(id)
            .is_some_and(|rect| rect.width() > preferred_size.x + 4.0)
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
                        ui.visuals_mut().override_text_color =
                            Some(ui_theme::ThemeTokens::from_context(ctx).text());
                        ui.set_width((preferred_size.x - 40.0).max(0.0));
                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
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

#[cfg(test)]
mod tests {
    use eframe::egui;

    use super::show_information_modal;

    fn test_screen() -> egui::Rect {
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(500.0, 384.0))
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
