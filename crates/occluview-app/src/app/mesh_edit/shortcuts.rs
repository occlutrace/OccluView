use eframe::egui;

use crate::app::workspace::history::HistoryDirection;
use crate::app::SceneContext;
use crate::layer_actions::LayerContextAction;
use crate::mesh_editor::overlay::EditorTab;

impl SceneContext<'_> {
    /// Runs the edit hotkeys without the guards in `handle_edit_shortcuts`:
    /// input ownership, modal dialogs, keyboard focus and the bridge tool.
    pub(in crate::app) fn handle_edit_shortcuts_unguarded(&mut self, ctx: &egui::Context) {
        // Sculpt hotkeys first so they claim the digit keys.
        if self.handle_sculpt_hotkeys(ctx) {
            ctx.request_repaint();
            return;
        }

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

        let delete_pressed = self.document.edit_mode.has_active_session()
            && self.tools.editor_tab == EditorTab::EditMesh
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
