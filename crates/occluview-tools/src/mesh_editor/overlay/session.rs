//! Status line and session commit bar of the mesh editor window. Both read the
//! panel state and leave it untouched; only [`commit_bar`] returns an action.

use eframe::egui;

use crate::i18n::{LocaleManager, message_id};
use crate::ui::icons::{AppIcon, paint};
use crate::ui::theme::{self, metrics};

use super::controls::{ToolCell, text_button, tool_cell};
use super::{MeshEditorAction, MeshEditorPanelState};

pub(super) fn status_line(ui: &mut egui::Ui, state: &MeshEditorPanelState, locale: &LocaleManager) {
    let tokens = theme::ThemeTokens::from_ui(ui);
    ui.add_space(metrics::SPACE_2XS);
    if state.status.busy || state.status.sculpt_pending {
        ui.spinner();
    } else if state.status.dirty {
        ui.horizontal(|ui| {
            let (icon_rect, _) = ui.allocate_exact_size(
                egui::Vec2::splat(metrics::MESH_EDITOR_STATUS_ICON_PX),
                egui::Sense::hover(),
            );
            paint(ui.painter(), icon_rect, AppIcon::Warn, tokens.warning());
            ui.label(
                egui::RichText::new(locale.tr(message_id!("meshedit-status-unsaved")))
                    .color(tokens.warning())
                    .size(metrics::FONT_SMALL_PX),
            );
        })
        .response
        .on_hover_text(locale.tr(message_id!("meshedit-status-unsaved-hint")));
    }
    let hint = if state.sculpt_armed.is_some() {
        locale.tr(message_id!("meshedit-status-hint-sculpt"))
    } else if state.selection.object {
        locale.tr(message_id!("meshedit-status-hint-object"))
    } else if state.selection.lasso {
        locale.tr(message_id!("meshedit-status-hint-lasso"))
    } else {
        locale.tr(message_id!("meshedit-status-hint-default"))
    };
    ui.label(
        egui::RichText::new(hint)
            .weak()
            .size(metrics::FONT_MICRO_PX),
    );
}

/// Undo/Redo, then Cancel (back to the session baseline) and Done.
pub(super) fn commit_bar(
    ui: &mut egui::Ui,
    state: &MeshEditorPanelState,
    enabled: bool,
    locale: &LocaleManager,
) -> Option<MeshEditorAction> {
    let mut action = None;
    ui.add_space(metrics::SPACE_MEDIUM_PX);
    ui.horizontal(|ui| {
        let spacing = ui.spacing().item_spacing.x;
        let history_button_width = metrics::MESH_EDITOR_HISTORY_BUTTON_WIDTH_PX;
        if tool_cell(
            ui,
            ToolCell {
                width: history_button_width,
                icon: AppIcon::Undo,
                label: &locale.tr(message_id!("meshedit-session-undo")),
                tooltip: &locale.tr(message_id!("meshedit-session-undo-hint")),
                enabled: state.history.undo && enabled && !state.status.sculpt_pending,
                active: false,
            },
        )
        .clicked()
        {
            action = Some(MeshEditorAction::Undo);
        }
        if tool_cell(
            ui,
            ToolCell {
                width: history_button_width,
                icon: AppIcon::Redo,
                label: &locale.tr(message_id!("meshedit-session-redo")),
                tooltip: &locale.tr(message_id!("meshedit-session-redo-hint")),
                enabled: state.history.redo && enabled && !state.status.sculpt_pending,
                active: false,
            },
        )
        .clicked()
        {
            action = Some(MeshEditorAction::Redo);
        }
        let commit_button_width =
            ((ui.available_width() - spacing) / 2.0).max(metrics::MESH_EDITOR_COMMIT_MIN_WIDTH_PX);
        if text_button(
            ui,
            commit_button_width,
            &locale.tr(message_id!("meshedit-session-cancel")),
            enabled,
            false,
        )
        .on_hover_text(locale.tr(message_id!("meshedit-session-cancel-hint")))
        .clicked()
        {
            action = Some(MeshEditorAction::Cancel);
        }
        if text_button(
            ui,
            commit_button_width,
            &locale.tr(message_id!("meshedit-session-done")),
            enabled,
            true,
        )
        .on_hover_text(locale.tr(message_id!("meshedit-session-done-hint")))
        .clicked()
        {
            action = Some(MeshEditorAction::Done);
        }
    });
    action
}
