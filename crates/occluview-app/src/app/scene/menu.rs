//! Scene actions for the empty-viewport context menu.

use eframe::egui;
use glam::Affine3A;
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

    /// Return every layer to the identity pose, as one undo step.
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
            .all(|entry| entry.transform == Affine3A::IDENTITY)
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
            .filter(|entry| entry.transform != Affine3A::IDENTITY)
            .map(SceneMesh::id)
            .collect();
        for entry in next.meshes_mut() {
            entry.transform = Affine3A::IDENTITY;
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

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        reason = "Scene menu tests assert fixture setup and expected layer transforms."
    )]

    use std::sync::Arc;

    use glam::Vec3;

    use super::*;
    use crate::app::app_test_support::{named_scene, push_named_layer, test_app};
    use crate::edit_mode::EditModeController;

    /// Horizontal offset of the upper test layer in scene units.
    const UPPER_LAYER_X_OFFSET: f32 = 5.0;
    /// X translation of the second moved layer in scene units.
    const MOVED_LAYER_X: f32 = -3.0;
    /// Undo entry limit used by edit mode tests.
    const EDIT_UNDO_LIMIT: usize = 4;
    /// Undo byte limit used by edit mode tests.
    const EDIT_UNDO_BYTES: usize = 1_000_000;

    #[test]
    fn resetting_positions_is_one_undoable_step() {
        let mut app = test_app("reset-positions");
        let mut scene = named_scene("lower", 0.0);
        push_named_layer(&mut scene, "upper", UPPER_LAYER_X_OFFSET);
        scene.meshes_mut()[0].transform = Affine3A::from_translation(Vec3::new(2.0, 1.0, 0.0));
        scene.meshes_mut()[1].transform =
            Affine3A::from_translation(Vec3::new(MOVED_LAYER_X, 0.5, 1.0));
        let moved = [scene.meshes()[0].transform, scene.meshes()[1].transform];
        assert_ne!(moved[0], Affine3A::IDENTITY, "fixture: layer 0 is moved");
        assert_ne!(moved[1], Affine3A::IDENTITY, "fixture: layer 1 is moved");
        app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

        app.active_context()
            .expect("live test scene")
            .reset_layer_positions(&egui::Context::default());

        let scene = app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene");
        assert!(
            scene
                .meshes()
                .iter()
                .all(|entry| entry.transform == Affine3A::IDENTITY),
            "every layer returns to the identity pose"
        );
        assert!(
            app.workspace.scenes[0].document.has_unsaved_mesh_edits(),
            "a reset is unsaved work: the viewer has no project file"
        );

        app.active_context()
            .expect("live test scene")
            .apply_history_navigation_now(false, &egui::Context::default());

        let restored = app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene");
        assert_eq!(restored.meshes()[0].transform, moved[0]);
        assert_eq!(restored.meshes()[1].transform, moved[1]);
    }

    #[test]
    fn resetting_positions_marks_only_layers_that_moved_as_unsaved() {
        let mut app = test_app("reset-positions-dirty");
        let mut scene = named_scene("lower", 0.0);
        push_named_layer(&mut scene, "upper", UPPER_LAYER_X_OFFSET);
        scene.meshes_mut()[0].transform = Affine3A::from_translation(Vec3::new(2.0, 1.0, 0.0));
        let moved_id = scene.meshes()[0].id();
        let untouched_id = scene.meshes()[1].id();
        app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

        app.active_context()
            .expect("live test scene")
            .reset_layer_positions(&egui::Context::default());

        let document = &app.workspace.scenes[0].document;
        assert!(document.unsaved_edit_layer_ids.contains(&moved_id));
        assert!(!document.unsaved_edit_layer_ids.contains(&untouched_id));
    }

    #[test]
    fn scene_menu_state_reports_layer_presence_and_any_moved_layer() {
        let mut app = test_app("scene-menu-state");
        app.workspace.scenes[0].document.scene = None;
        let state = app
            .active_context()
            .expect("live test scene")
            .scene_menu_state();
        assert!(!state.has_layers);
        assert!(!state.any_moved);

        let mut scene = named_scene("lower", 0.0);
        scene.meshes_mut()[0].transform = Affine3A::from_translation(Vec3::new(1.0, 0.0, 0.0));
        app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
        let state = app
            .active_context()
            .expect("live test scene")
            .scene_menu_state();
        assert!(state.has_layers);
        assert!(state.any_moved);
    }

    #[test]
    fn resetting_positions_marks_the_scene_used_and_discloses_missing_undo() {
        let mut app = test_app("reset-positions-locked");
        let mut scene = named_scene("lower", 0.0);
        scene.meshes_mut()[0].transform = Affine3A::from_translation(Vec3::new(2.0, 1.0, 0.0));
        app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
        app.workspace.scenes[0].document.edit_mode = EditModeController::new(0, 0);

        app.active_context()
            .expect("live test scene")
            .reset_layer_positions(&egui::Context::default());

        let scene = app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene");
        assert_eq!(scene.meshes()[0].transform, Affine3A::IDENTITY);
        assert!(app.workspace.scenes[0].preserve_on_transfer_undo);
        let locale = crate::i18n::LocaleManager::for_tests();
        let expected = locale.tr_with(
            message_id!("edit-locked-status"),
            &[("status", &locale.tr(message_id!("scene-positions-reset")))],
        );
        assert_eq!(
            app.workspace.scenes[0]
                .presentation
                .status_message
                .as_deref(),
            Some(expected.as_str())
        );
    }

    #[test]
    fn fitting_the_view_marks_the_scene_used() {
        let mut app = test_app("fit-view-marks-used");
        app.workspace.scenes[0].document.scene = Some(Arc::new(named_scene("lower", 0.0)));
        let ctx = egui::Context::default();
        let mut context = app.active_context().expect("live test scene");

        context.apply_scene_context_action(SceneContextAction::FitView, &ctx);

        assert!(*context.preserve_on_transfer_undo);
        assert!(context.render.camera.is_some());
    }

    #[test]
    fn resetting_positions_while_busy_reports_without_changing_the_scene() {
        let mut app = test_app("reset-positions-busy");
        let mut scene = named_scene("lower", 0.0);
        let moved = Affine3A::from_translation(Vec3::new(2.0, 1.0, 0.0));
        scene.meshes_mut()[0].transform = moved;
        let layer_id = scene.meshes()[0].id();
        app.workspace.scenes[0].document.scene = Some(Arc::new(scene.clone()));
        let mut edit_mode = EditModeController::new(EDIT_UNDO_LIMIT, EDIT_UNDO_BYTES);
        assert!(
            edit_mode
                .begin_scene_edit(&scene, layer_id, EditModeCommand::MoveLayer)
                .is_some()
        );
        app.workspace.scenes[0].document.edit_mode = edit_mode;

        app.active_context()
            .expect("live test scene")
            .reset_layer_positions(&egui::Context::default());

        let scene = app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene");
        assert_eq!(scene.meshes()[0].transform, moved);
        assert_eq!(
            app.workspace.scenes[0]
                .presentation
                .status_message
                .as_deref(),
            Some(
                crate::i18n::LocaleManager::for_tests()
                    .tr(message_id!("repair-edit-busy"))
                    .as_str()
            )
        );
    }
}
