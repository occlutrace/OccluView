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
            .is_some_and(|rect| rect.width() > preferred_size.x + metrics::SPACE_XS)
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
            // Takes clicks and drags, and stays out of the Tab order: it shows no focus.
            egui::UiBuilder::new().sense(egui::Sense::CLICK | egui::Sense::DRAG),
            |ui| {
                frame
                    .show(ui, |ui| {
                        // Window surface, so labels use theme ink, not button ink.
                        ui.visuals_mut().override_text_color = Some(theme.text());
                        ui.set_width((preferred_size.x - frame_margin.x).max(0.0));
                        ui.spacing_mut().item_spacing =
                            egui::vec2(metrics::SPACE_M, metrics::SPACE_M);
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
                    .sense(egui::Sense::CLICK | egui::Sense::DRAG)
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
mod tests;
