//! Centered modal card for product-information and result dialogs.

use egui;

use crate::ui::icons::AppIcon;
use crate::ui::theme::{self, TitleBar, metrics};

const BACKDROP_ALPHA: u8 = 88;

/// Inner margin of a modal body in points.
const MODAL_BODY_PADDING: i8 = 10;

/// Optional title row and icon of a dialog.
#[derive(Clone, Copy)]
pub struct DialogSpec<'a> {
    /// Left-aligned dialog title.
    pub title: &'a str,
    /// Optional icon before the title.
    pub icon: Option<AppIcon>,
    /// Accessible name and tooltip of the close cross.
    pub close_label: &'a str,
}

#[derive(Clone, Copy)]
struct ModalShape<'a> {
    default_size: egui::Vec2,
    dialog: Option<DialogSpec<'a>>,
}

/// Show a centered modal card over a clickable backdrop and return its response.
pub fn show_information_modal<T>(
    ctx: &egui::Context,
    id: egui::Id,
    default_size: egui::Vec2,
    close_label: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> T,
) -> egui::ModalResponse<T> {
    show_modal(
        ctx,
        id,
        ModalShape {
            default_size,
            dialog: None,
        },
        close_label,
        add_contents,
    )
}

/// Show a modal card with the shared 28-high title bar and a close cross.
pub fn show_dialog<T>(
    ctx: &egui::Context,
    id: egui::Id,
    default_size: egui::Vec2,
    dialog: DialogSpec<'_>,
    add_contents: impl FnOnce(&mut egui::Ui) -> T,
) -> egui::ModalResponse<T> {
    show_modal(
        ctx,
        id,
        ModalShape {
            default_size,
            dialog: Some(dialog),
        },
        dialog.close_label,
        add_contents,
    )
}

fn show_modal<T>(
    ctx: &egui::Context,
    id: egui::Id,
    shape: ModalShape<'_>,
    close_label: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> T,
) -> egui::ModalResponse<T> {
    let viewport = ctx.content_rect();
    let bounds = viewport.shrink(metrics::DIALOG_VIEWPORT_MARGIN_PX);
    let theme = theme::ThemeTokens::from_context(ctx);
    let frame = theme::window_frame(theme);
    let preferred_size = egui::vec2(
        shape
            .default_size
            .x
            .min(metrics::DIALOG_MAX_WIDTH_PX)
            .min(bounds.width()),
        shape.default_size.y.min(bounds.height()),
    );
    let modal_layer = egui::LayerId::new(egui::Order::Foreground, id);
    let is_top_modal = ctx.memory_mut(|memory| {
        memory.set_modal_layer(modal_layer);
        memory.top_modal_layer() == Some(modal_layer)
    });
    let any_popup_open = egui::Popup::is_any_open(ctx);
    let backdrop_label = shape.dialog.is_none().then_some(close_label);
    let backdrop_response = modal_backdrop(ctx, id, viewport, backdrop_label);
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
            egui::UiBuilder::new().sense(egui::Sense::CLICK | egui::Sense::DRAG),
            |ui| {
                frame
                    .show(ui, |ui| {
                        modal_card(ui, theme, shape.dialog, preferred_size, add_contents)
                    })
                    .inner
            },
        )
        .inner
    });
    let (inner, close_clicked) = card.inner;
    let mut response = card.response;
    if close_clicked {
        response.set_close();
    }
    egui::ModalResponse {
        response,
        backdrop_response,
        inner,
        is_top_modal,
        any_popup_open,
    }
}

fn modal_card<T>(
    ui: &mut egui::Ui,
    theme: theme::ThemeTokens,
    dialog: Option<DialogSpec<'_>>,
    preferred_size: egui::Vec2,
    add_contents: impl FnOnce(&mut egui::Ui) -> T,
) -> (T, bool) {
    // Window surface, so labels use theme ink, not button ink.
    ui.visuals_mut().override_text_color = Some(theme.text());
    ui.set_width((preferred_size.x - 2.0).max(0.0));
    let mut close_clicked = false;
    if let Some(dialog) = dialog {
        let bar = TitleBar {
            title: dialog.title,
            icon: dialog.icon,
            close_label: dialog.close_label,
            close_enabled: true,
            drag: None,
            tooltip: None,
        };
        close_clicked = theme::title_bar(ui, bar);
    }
    let inner = egui::Frame::NONE
        .inner_margin(egui::Margin::same(MODAL_BODY_PADDING))
        .show(ui, |ui| {
            theme::style_window_body(ui, theme);
            ui.set_width(ui.available_width());
            ui.style_mut().interaction.selectable_labels = false;
            ui.style_mut().interaction.multi_widget_text_select = false;
            add_contents(ui)
        })
        .inner;
    (inner, close_clicked)
}

/// Clickable backdrop behind the modal card; clicking it requests dismissal.
fn modal_backdrop(
    ctx: &egui::Context,
    id: egui::Id,
    viewport: egui::Rect,
    close_label: Option<&str>,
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
    if let Some(close_label) = close_label {
        crate::ui::accessibility::button(&backdrop_response, close_label, true, None);
    }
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
