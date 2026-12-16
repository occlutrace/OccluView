//! Sculpt tool arming, editor-tab entry, and hotkeys.

use eframe::egui;

use super::super::SceneContext;
use crate::mesh_editor::overlay::EditorTab;
use crate::sculpt::tool::SculptToolKind;

impl SceneContext<'_> {
    /// Toggle `kind` for the viewport: commit any live stroke first, then arm or disarm the brush
    /// and keep the Sculpt tab, status line and session in step. A failed commit cancels
    /// the toggle.
    pub(in crate::app) fn toggle_sculpt_tool(&mut self, kind: SculptToolKind, ctx: &egui::Context) {
        if !self.commit_sculpt_stroke(ctx) {
            return;
        }
        self.tools.sculpt.toggle(kind);
        if self.tools.sculpt.armed.is_some() {
            if self.persistence.settings.last_sculpt_tool != kind {
                self.persistence.settings.last_sculpt_tool = kind;
                if self.persistence.settings.remember_sculpt_brush {
                    self.persistence.settings_persistence.mark_dirty();
                }
            }
            self.tools.editor_tab = EditorTab::Sculpt;
            self.document.mesh_selection_drag = None;
            self.prepare_armed_sculpt_session();
        } else if !self.tools.sculpt.worker_has_pending_work() {
            // The worker owns a queued Finish until the next poll.
            self.tools.sculpt.disarm();
        }
        let scale_blocked = self.armed_sculpt_scale_blocked();
        self.scene_ui.status_message = Some(match self.tools.sculpt.armed {
            Some(_) if scale_blocked => self
                .ui
                .locale
                .tr(crate::i18n::message_id!("sculpt-nonuniform-scale")),
            Some(SculptToolKind::AddRemove) if self.tools.sculpt.worker.is_some() => self
                .ui
                .locale
                .tr(crate::i18n::message_id!("sculpt-armed-addremove")),
            Some(SculptToolKind::Smooth) if self.tools.sculpt.worker.is_some() => self
                .ui
                .locale
                .tr(crate::i18n::message_id!("sculpt-armed-smooth")),
            Some(_) => self
                .ui
                .locale
                .tr(crate::i18n::message_id!("sculpt-preparing")),
            None => self.ui.locale.tr(crate::i18n::message_id!("sculpt-off")),
        });
        self.render.invalidation.selection_changed();
        ctx.request_repaint();
    }

    /// Switch the editor tab; leaving Sculpt aborts the stroke and disarms, entering
    /// Sculpt arms the last tool.
    pub(in crate::app) fn switch_editor_tab(&mut self, tab: EditorTab, ctx: &egui::Context) {
        if self.tools.editor_tab == tab {
            return;
        }
        self.tools.editor_tab = tab;
        match tab {
            EditorTab::EditMesh => {
                self.abort_sculpt_stroke();
                self.tools.sculpt.disarm();
            }
            EditorTab::Sculpt if self.tools.sculpt.armed.is_none() => {
                self.toggle_sculpt_tool(self.persistence.settings.last_sculpt_tool, ctx);
            }
            EditorTab::Sculpt => {}
        }
        self.render.invalidation.selection_changed();
        ctx.request_repaint();
    }

    /// In Mesh Editor, `1` arms Add/Remove and `2` arms Smooth; text fields keep digits.
    pub(in crate::app) fn handle_sculpt_hotkeys(&mut self, ctx: &egui::Context) -> bool {
        if !self.document.edit_mode.has_active_session() || ctx.egui_wants_keyboard_input() {
            return false;
        }
        if consume_plain_or_shift_key(ctx, egui::Key::Num1) {
            self.arm_sculpt_tool(SculptToolKind::AddRemove, ctx);
            return true;
        }
        if consume_plain_or_shift_key(ctx, egui::Key::Num2) {
            self.arm_sculpt_tool(SculptToolKind::Smooth, ctx);
            return true;
        }
        false
    }

    /// Arm a tool; the hotkey only ever turns one on.
    fn arm_sculpt_tool(&mut self, kind: SculptToolKind, ctx: &egui::Context) {
        if self.tools.sculpt.armed != Some(kind) {
            self.toggle_sculpt_tool(kind, ctx);
        }
    }
}

/// Consume `key` with no modifier or with Shift; Shift does not change the mode.
fn consume_plain_or_shift_key(ctx: &egui::Context, key: egui::Key) -> bool {
    ctx.input_mut(|input| {
        input.consume_key(egui::Modifiers::NONE, key)
            || input.consume_key(egui::Modifiers::SHIFT, key)
    })
}
