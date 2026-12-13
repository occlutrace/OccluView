use super::super::workspace::history::HistoryDirection;
use super::super::{egui, LayerContextAction, SceneContext};

impl SceneContext<'_> {
    /// `_unguarded`, not `_impl`: calling it skips the dialog check.
    pub(in crate::app) fn handle_edit_shortcuts_unguarded(&mut self, ctx: &egui::Context) {
        // Sculpt tool hotkeys (1 = Add/Remove, 2 = Smooth). Mesh Editor only,
        // handled before the other shortcuts so they claim the digit keys first.
        if self.handle_sculpt_hotkeys(ctx) {
            ctx.request_repaint();
            return;
        }

        // Cmd+A is consumed while a session is open; the selection call still
        // refuses while busy or when no face is visible.
        let select_all_pressed = self.document.edit_mode.has_active_session()
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::A));
        let selected_all =
            select_all_pressed
                && self.document.scene.as_ref().is_some_and(|scene| {
                    self.document.edit_mode.select_all_visible_selections(scene)
                });
        if selected_all {
            self.render.invalidation.selection_changed();
            self.scene_ui.status_message = self.document.scene.as_ref().map(|scene| {
                self.ui.locale.tr_plural(
                    crate::i18n::message_id!("edit-selected-faces"),
                    &[],
                    &[(
                        "faces",
                        self.document.edit_mode.visible_selected_face_count(scene),
                    )],
                )
            });
            ctx.request_repaint();
            return;
        }

        // Delete/Backspace removes the selected faces during an edit session.
        // Consumed only when it can actually act.
        let delete_pressed = self.document.edit_mode.has_active_session()
            && self.document.scene.as_ref().is_some_and(|scene| {
                self.document.edit_mode.visible_selected_face_count(scene) > 0
            })
            && !self.document.edit_mode.is_busy()
            && !self.tools.sculpt.is_busy()
            && ctx.input_mut(|input| {
                input.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                    || input.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
            });
        if delete_pressed {
            self.request_edit_session_action(LayerContextAction::DeleteSelectedFaces, ctx);
            return;
        }

        // Redo before undo: Ctrl+Shift+Z must not fall through to plain Ctrl+Z.
        let redo_pressed = self
            .document
            .edit_mode
            .next_history_step(HistoryDirection::Redo)
            .is_some()
            && ctx.input_mut(|input| {
                input.consume_key(egui::Modifiers::COMMAND, egui::Key::Y)
                    || input.consume_key(
                        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                        egui::Key::Z,
                    )
            });
        let undo_pressed = !redo_pressed
            && self
                .document
                .edit_mode
                .next_history_step(HistoryDirection::Undo)
                .is_some()
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Z));
        if !redo_pressed && !undo_pressed {
            return;
        }
        self.apply_history_navigation(redo_pressed, ctx);
    }
}
