//! Scene actions for the empty-viewport context menu.

use eframe::egui;
use glam::{Affine3A, Vec3};
use occluview_core::{SceneMesh, SceneMeshId};

use crate::app::SceneContext;
use crate::edit_mode::EditModeCommand;
use crate::i18n::message_id;
use crate::layers_overlay::SceneContextAction;

/// Empty-viewport scene menu state: layer presence and whether any layer moved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::app) struct SceneMenuState {
    pub(in crate::app) has_layers: bool,
    pub(in crate::app) any_moved: bool,
}

impl SceneContext<'_> {
    /// Whether the scene has layers and whether any moved.
    pub(in crate::app) fn scene_menu_state(&self) -> SceneMenuState {
        let Some(scene) = self.document.scene.as_ref() else {
            return SceneMenuState::default();
        };
        let has_layers = !scene.meshes().is_empty();
        let any_moved = scene
            .meshes()
            .iter()
            .any(|entry| entry.transform != Affine3A::IDENTITY);
        SceneMenuState {
            has_layers,
            any_moved,
        }
    }

    /// Run one empty-viewport context menu action.
    pub(in crate::app) fn apply_scene_context_action(
        &mut self,
        action: SceneContextAction,
        ctx: &egui::Context,
    ) {
        match action {
            SceneContextAction::SaveScene => self.save_scene_dialog(),
            SceneContextAction::SaveEachLayer => self.save_each_layer_dialog(),
            SceneContextAction::ResetPositions => self.reset_layer_positions(ctx),
            SceneContextAction::FitView => {
                *self.preserve_on_transfer_undo = true;
                self.reset_camera_to_home();
                ctx.request_repaint();
            }
        }
    }

    /// Return every layer to its unit origin (identity, scaled to its units), as one undo step.
    fn reset_layer_positions(&mut self, ctx: &egui::Context) {
        let Some(scene) = self.document.scene.clone() else {
            return;
        };
        let mut next = scene.as_ref().clone();
        let Some(focus) = next.meshes().first().map(SceneMesh::id) else {
            return;
        };
        if next
            .meshes()
            .iter()
            .all(|entry| entry.transform == unit_origin(entry))
        {
            self.scene_ui.status_message =
                Some(self.ui.locale.tr(message_id!("scene-already-origin")));
            return;
        }

        let Some(token) =
            self.document
                .edit_mode
                .begin_scene_edit(&next, focus, EditModeCommand::MoveLayer)
        else {
            self.scene_ui.status_message = Some(self.ui.locale.tr(message_id!("repair-edit-busy")));
            ctx.request_repaint();
            return;
        };
        let moved: Vec<SceneMeshId> = next
            .meshes()
            .iter()
            .filter(|entry| entry.transform != unit_origin(entry))
            .map(SceneMesh::id)
            .collect();
        for entry in next.meshes_mut() {
            let origin = unit_origin(entry);
            entry.transform = origin;
        }
        let finish = self
            .document
            .edit_mode
            .finish_scene_edit_success(token, &next);
        if finish != crate::edit_mode::BusyFinish::Applied {
            tracing::warn!(?finish, "reset positions finish did not apply");
        }
        let undoable = self.document.edit_mode.last_edit_undoable();
        self.set_scene(next, false);
        for layer in moved {
            self.document.mark_mesh_edits_unsaved(layer);
        }
        *self.preserve_on_transfer_undo = true;
        let status = self.ui.locale.tr(message_id!("scene-positions-reset"));
        let status = if undoable {
            status
        } else {
            self.ui
                .locale
                .tr_with(message_id!("edit-locked-status"), &[("status", &status)])
        };
        self.scene_ui.status_message = Some(status);
        ctx.request_repaint();
    }
}

/// Placement a layer returns to: identity, scaled by its confirmed units.
fn unit_origin(entry: &SceneMesh) -> Affine3A {
    Affine3A::from_scale(Vec3::splat(entry.mesh_units_to_mm()))
}

#[cfg(test)]
mod tests;
