//! Status line and session commit bar of the mesh editor window.
//!
//! Presentation only: both functions return a [`MeshEditorAction`] and leave
//! session state untouched.

use eframe::egui;

use super::{MeshEditorAction, MeshEditorPanelState};
use crate::ui::icons::AppIcon;
use crate::ui::ui_theme;

use super::sections::{tool_cell, text_button};

/// Status line: a spinner or unsaved marker, then the hint for the active tool mode.
pub(super) fn status_line(
    ui: &mut egui::Ui,
    state: &MeshEditorPanelState,
    locale: &crate::i18n::LocaleManager,
) {
    ui.add_space(3.0);
    if state.busy || state.sculpt_pending {
        ui.spinner();
    } else if state.dirty {
        ui.horizontal(|ui| {
            let (icon_rect, _) =
                ui.allocate_exact_size(egui::vec2(13.0, 13.0), egui::Sense::hover());
            crate::ui::icons::paint(ui.painter(), icon_rect, AppIcon::Warn, ui_theme::ThemeTokens::from_ui(ui).warning());
            ui.label(
                egui::RichText::new(locale.tr(crate::i18n::message_id!("meshedit-status-unsaved")))
                    .color(ui_theme::ThemeTokens::from_ui(ui).warning())
                    .size(11.0),
            );
        })
        .response
        .on_hover_text(locale.tr(crate::i18n::message_id!("meshedit-status-unsaved-hint")));
    }
    let hint = if state.sculpt_armed.is_some() {
        locale.tr(crate::i18n::message_id!("meshedit-status-hint-sculpt"))
    } else if state.object_mode {
        locale.tr(crate::i18n::message_id!("meshedit-status-hint-object"))
    } else if state.lasso_armed {
        locale.tr(crate::i18n::message_id!("meshedit-status-hint-lasso"))
    } else {
        locale.tr(crate::i18n::message_id!("meshedit-status-hint-default"))
    };
    ui.label(egui::RichText::new(hint).weak().size(10.0));
}

/// Undo/Redo on the left, then Cancel and the accented Done. Cancel reverts to
/// the session baseline.
pub(super) fn commit_bar(
    ui: &mut egui::Ui,
    state: &MeshEditorPanelState,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<MeshEditorAction> {
    let mut action = None;
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let spacing = ui.spacing().item_spacing.x;
        // History cluster (left).
        let history_button_width = 42.0;
        if tool_cell(
            ui,
            history_button_width,
            AppIcon::Undo,
            &locale.tr(crate::i18n::message_id!("meshedit-session-undo")),
            &locale.tr(crate::i18n::message_id!("meshedit-session-undo-hint")),
            state.can_undo && enabled && !state.sculpt_pending,
            false,
        )
        .clicked()
        {
            action = Some(MeshEditorAction::Undo);
        }
        if tool_cell(
            ui,
            history_button_width,
            AppIcon::Redo,
            &locale.tr(crate::i18n::message_id!("meshedit-session-redo")),
            &locale.tr(crate::i18n::message_id!("meshedit-session-redo-hint")),
            state.can_redo && enabled && !state.sculpt_pending,
            false,
        )
        .clicked()
        {
            action = Some(MeshEditorAction::Redo);
        }
        // Commit cluster (right): Cancel and Done fill the remaining width.
        let commit_button_width = ((ui.available_width() - spacing) / 2.0).max(48.0);
        if text_button(
            ui,
            commit_button_width,
            &locale.tr(crate::i18n::message_id!("meshedit-session-cancel")),
            enabled,
            false,
        )
        .on_hover_text(locale.tr(crate::i18n::message_id!("meshedit-session-cancel-hint")))
        .clicked()
        {
            action = Some(MeshEditorAction::Cancel);
        }
        if text_button(
            ui,
            commit_button_width,
            &locale.tr(crate::i18n::message_id!("meshedit-session-done")),
            enabled,
            true,
        )
        .on_hover_text(locale.tr(crate::i18n::message_id!("meshedit-session-done-hint")))
        .clicked()
        {
            action = Some(MeshEditorAction::Done);
        }
    });
    action
}
