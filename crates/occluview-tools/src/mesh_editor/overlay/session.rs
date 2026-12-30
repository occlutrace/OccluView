//! Status line and session commit bar of the mesh editor window.

use eframe::egui;

use crate::i18n::{LocaleManager, message_id};
use crate::ui::icons::{AppIcon, paint};
use crate::ui::theme::{self, ButtonKind, ThemeTokens, button_width, metrics};

use super::{MeshEditorAction, MeshEditorPanelState};

pub(super) fn status_hint(state: &MeshEditorPanelState, locale: &LocaleManager) -> String {
    if state.sculpt_armed.is_some() {
        locale.tr(message_id!("meshedit-status-hint-sculpt"))
    } else if state.selection.object {
        locale.tr(message_id!("meshedit-status-hint-object"))
    } else if state.selection.lasso {
        locale.tr(message_id!("meshedit-status-hint-lasso"))
    } else {
        locale.tr(message_id!("meshedit-status-hint-default"))
    }
}

pub(super) fn status_line(ui: &mut egui::Ui, state: &MeshEditorPanelState, locale: &LocaleManager) {
    let tokens = ThemeTokens::from_ui(ui);
    if state.status.busy || state.status.sculpt_pending {
        ui.spinner();
    } else if state.status.dirty {
        let response = ui
            .horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(
                    egui::Vec2::splat(metrics::MESH_EDITOR_STATUS_ICON_PX),
                    egui::Sense::hover(),
                );
                paint(ui.painter(), icon_rect, AppIcon::Warn, tokens.warning());
                ui.label(
                    egui::RichText::new(locale.tr(message_id!("meshedit-status-unsaved")))
                        .color(tokens.warning())
                        .size(metrics::WINDOW_SECONDARY_PX),
                );
            })
            .response;
        response.on_hover_text(locale.tr(message_id!("meshedit-status-unsaved-hint")));
    }
}

/// Undo/Redo quiet buttons at the left, Cancel and Done at the right.
pub(super) fn commit_bar(
    ui: &mut egui::Ui,
    state: &MeshEditorPanelState,
    enabled: bool,
    locale: &LocaleManager,
) -> Option<MeshEditorAction> {
    let undo = locale.tr(message_id!("meshedit-session-undo"));
    let redo = locale.tr(message_id!("meshedit-session-redo"));
    let cancel = locale.tr(message_id!("meshedit-session-cancel"));
    let done = locale.tr(message_id!("meshedit-session-done"));
    let undo_enabled = state.history.undo && enabled && !state.status.sculpt_pending;
    let redo_enabled = state.history.redo && enabled && !state.status.sculpt_pending;
    let available = ui.available_width().max(1.0);
    let width_sum = button_width(ui, Some(AppIcon::Undo), &undo)
        + button_width(ui, Some(AppIcon::Redo), &redo)
        + button_width(ui, None, &cancel)
        + button_width(ui, None, &done)
        + metrics::SPACE_XL;
    let mut action = None;
    if width_sum <= available {
        ui.allocate_ui_with_layout(
            egui::vec2(available, metrics::WINDOW_CONTROL_HEIGHT_PX),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                undo_redo_buttons(ui, state, undo_enabled, redo_enabled, locale, &mut action);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    cancel_done_buttons(ui, enabled, locale, &mut action);
                });
            },
        );
    } else {
        ui.allocate_ui_with_layout(
            egui::vec2(available, metrics::WINDOW_CONTROL_HEIGHT_PX),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                undo_redo_buttons(ui, state, undo_enabled, redo_enabled, locale, &mut action);
            },
        );
        ui.allocate_ui_with_layout(
            egui::vec2(available, metrics::WINDOW_CONTROL_HEIGHT_PX),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                cancel_done_buttons(ui, enabled, locale, &mut action);
            },
        );
    }
    action
}

#[expect(
    clippy::too_many_arguments,
    reason = "one call site; a struct would only rename these values"
)]
fn undo_redo_buttons(
    ui: &mut egui::Ui,
    state: &MeshEditorPanelState,
    undo_enabled: bool,
    redo_enabled: bool,
    locale: &LocaleManager,
    action: &mut Option<MeshEditorAction>,
) {
    let undo = locale.tr(message_id!("meshedit-session-undo"));
    let redo = locale.tr(message_id!("meshedit-session-redo"));
    let undo = theme::quiet_icon_button(ui, AppIcon::Undo, &undo, undo_enabled)
        .on_hover_text(locale.tr(message_id!("meshedit-session-undo-hint")));
    if undo.clicked() {
        *action = Some(MeshEditorAction::Undo);
    }
    let redo = theme::quiet_icon_button(ui, AppIcon::Redo, &redo, redo_enabled)
        .on_hover_text(locale.tr(message_id!("meshedit-session-redo-hint")));
    if redo.clicked() {
        *action = Some(MeshEditorAction::Redo);
    }
    let _ = state;
}

fn cancel_done_buttons(
    ui: &mut egui::Ui,
    enabled: bool,
    locale: &LocaleManager,
    action: &mut Option<MeshEditorAction>,
) {
    let cancel = locale.tr(message_id!("meshedit-session-cancel"));
    let done = locale.tr(message_id!("meshedit-session-done"));
    let done = theme::window_button(ui, None, &done, ButtonKind::Primary, enabled)
        .on_hover_text(locale.tr(message_id!("meshedit-session-done-hint")));
    if done.clicked() {
        *action = Some(MeshEditorAction::Done);
    }
    let cancel = theme::window_button(ui, None, &cancel, ButtonKind::Quiet, enabled)
        .on_hover_text(locale.tr(message_id!("meshedit-session-cancel-hint")));
    if cancel.clicked() {
        *action = Some(MeshEditorAction::Cancel);
    }
}
