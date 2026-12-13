//! Viewport integration for the mesh editor: session hotkeys, panel actions,
//! selection gestures, undo/redo.
//!
//! `show_mesh_editor_overlay` and `paint_mesh_selection_drag_overlay_impl` are
//! called from `app/render/scene.rs`.
use super::super::mesh_editor_overlay as mesh_editor;
use super::super::workspace::commands::WorkspaceCommand;
use super::super::workspace::history::{HistoryDirection, HistoryStepKind};
use super::super::{
    apply_last_mesh_edit_redo_with_status, apply_last_mesh_edit_undo_with_status,
    apply_visible_selected_face_mesh_edit_action_with_limit, egui, AppErrorAction, AppErrorDialog,
    LayerContextAction, MeshEditorAction, SceneContext,
};

impl SceneContext<'_> {
    pub(in crate::app) fn show_mesh_editor_overlay(
        &mut self,
        viewport_rect: egui::Rect,
        ctx: &egui::Context,
    ) {
        if !self.document.edit_mode.has_active_session() {
            return;
        }
        let Some(scene) = self.document.scene.as_ref() else {
            return;
        };
        let state = mesh_editor::MeshEditorPanelState {
            selected_face_count: self.document.edit_mode.visible_selected_face_count(scene),
            can_undo: self.document.edit_mode.undo_layer_id().is_some(),
            can_redo: self.document.edit_mode.redo_layer_id().is_some(),
            lasso_armed: self.document.edit_mode.lasso_armed(),
            object_mode: self.document.edit_mode.object_mode(),
            through_mesh: self.document.edit_mode.through_mesh(),
            sculpt_armed: self.tools.sculpt.armed,
            dirty: self.document.edit_mode.is_dirty(),
            busy: self.document.edit_mode.is_busy(),
            sculpt_pending: self.tools.sculpt.is_busy(),
            active_tab: self.tools.editor_tab,
        };
        let Some(action) = mesh_editor::show(ctx, self.scene_key, viewport_rect, state, &self.ui.locale)
        else {
            return;
        };

        if self.handle_mesh_editor_ui_action(action, ctx) {
            return;
        }

        let layer_action = match action {
            MeshEditorAction::Delete => LayerContextAction::DeleteSelectedFaces,
            MeshEditorAction::Crop => LayerContextAction::CropToSelectedFaces,
            MeshEditorAction::Cut => LayerContextAction::CutSelectionToNewLayer,
            MeshEditorAction::Separate => LayerContextAction::SeparateSelectedComponents,
            MeshEditorAction::CloseHoles => LayerContextAction::CloseHoles,
            MeshEditorAction::SwitchTab(_)
            | MeshEditorAction::SelectAll
            | MeshEditorAction::InvertSelection
            | MeshEditorAction::ClearSelection
            | MeshEditorAction::Undo
            | MeshEditorAction::Redo
            | MeshEditorAction::ToggleLasso
            | MeshEditorAction::ToggleObject
            | MeshEditorAction::ToggleThroughMesh
            | MeshEditorAction::ToggleSculpt(_)
            | MeshEditorAction::Done
            | MeshEditorAction::Cancel => return,
        };
        self.request_edit_session_action(layer_action, ctx);
    }

    pub(super) fn request_edit_session_action(
        &mut self,
        layer_action: LayerContextAction,
        ctx: &egui::Context,
    ) {
        if self.tools.sculpt.is_busy() {
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("sculpt-finishing")),
            );
            ctx.request_repaint();
            return;
        }
        let Some(scene) = self.document.scene.clone() else {
            return;
        };
        let selected_layers = self
            .document
            .edit_mode
            .visible_selection_plan(&scene)
            .into_iter()
            .map(|selection| selection.layer_id)
            .collect::<Vec<_>>();
        if selected_layers.is_empty() {
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("edit-select-faces-first")),
            );
            return;
        }
        let ids_before = scene
            .meshes()
            .iter()
            .map(occluview_core::SceneMesh::id)
            .collect::<Vec<_>>();
        let mut draft = scene.as_ref().clone();
        let close_holes_limit_mm = (layer_action == LayerContextAction::CloseHoles)
            .then(|| mesh_editor::close_holes_limit_mm(ctx, self.scene_key))
            .flatten();
        match apply_visible_selected_face_mesh_edit_action_with_limit(
            &mut draft,
            &mut self.document.edit_mode,
            layer_action,
            close_holes_limit_mm,
        ) {
            Ok(outcome) if outcome.apply.scene_changed => {
                let spawned = draft
                    .meshes()
                    .iter()
                    .map(occluview_core::SceneMesh::id)
                    .filter(|id| !ids_before.contains(id))
                    .collect::<Vec<_>>();
                self.commit_structural_scene(Some(scene.as_ref()), draft, ctx);
                for layer_id in outcome.changed_layers.iter().chain(&spawned) {
                    self.document.mark_mesh_edits_unsaved(*layer_id);
                }
                self.scene_ui.status_message =
                    Some(super::super::app_layer_edits::selection_batch_status(
                        &outcome,
                        scene.as_ref(),
                        &self.document.current_paths,
                        super::super::app_layer_edits::SelectionActionOptions {
                            action: layer_action,
                            close_holes_limit_mm,
                        },
                        &self.ui.locale,
                    ));
            }
            Ok(outcome) => {
                self.scene_ui.status_message =
                    Some(super::super::app_layer_edits::selection_batch_status(
                        &outcome,
                        scene.as_ref(),
                        &self.document.current_paths,
                        super::super::app_layer_edits::SelectionActionOptions {
                            action: layer_action,
                            close_holes_limit_mm,
                        },
                        &self.ui.locale,
                    ));
                ctx.request_repaint();
            }
            Err(error) => {
                let summary = self.ui.locale.tr_with(
                    crate::i18n::message_id!("edit-apply-failed-summary"),
                    &[("detail", &error.to_string())],
                );
                self.scene_ui.status_message = Some(summary.clone());
                self.ui.app_error = Some(AppErrorDialog {
                    title: self
                        .ui
                        .locale
                        .tr(crate::i18n::message_id!("edit-apply-failed-title")),
                    summary,
                    details: format!("Multi-layer selection edit failed\n\nError:\n{error:#}"),
                    action: AppErrorAction::None,
                });
                ctx.request_repaint();
            }
        }
    }

    /// Toggle the lasso. Either way the sculpt brush is disarmed and any
    /// half-drawn drag is dropped.
    fn toggle_lasso_mode(&mut self, ctx: &egui::Context) {
        if !self
            .document
            .edit_mode
            .set_lasso_armed(!self.document.edit_mode.lasso_armed())
        {
            return;
        }
        self.abort_sculpt_stroke();
        self.tools.sculpt.disarm();
        self.document.mesh_selection_drag = None;
        self.render.invalidation.overlay_tools_changed();
        self.scene_ui.status_message = Some(if self.document.edit_mode.lasso_armed() {
            self.ui
                .locale
                .tr(crate::i18n::message_id!("sculpt-lasso-armed"))
        } else {
            self.ui
                .locale
                .tr(crate::i18n::message_id!("sculpt-lasso-off"))
        });
        ctx.request_repaint();
    }

    /// Toggle Object pick on/off. Arming it disarms the lasso (mutually
    /// exclusive gestures) and drops any half-drawn lasso/marquee so nothing
    /// stale lingers under the new gesture.
    fn toggle_object_select_mode(&mut self, ctx: &egui::Context) {
        if !self
            .document
            .edit_mode
            .set_object_mode(!self.document.edit_mode.object_mode())
        {
            return;
        }
        self.abort_sculpt_stroke();
        self.tools.sculpt.disarm();
        self.document.mesh_selection_drag = None;
        self.render.invalidation.overlay_tools_changed();
        self.scene_ui.status_message = Some(if self.document.edit_mode.object_mode() {
            self.ui
                .locale
                .tr(crate::i18n::message_id!("sculpt-object-on"))
        } else {
            self.ui
                .locale
                .tr(crate::i18n::message_id!("sculpt-object-off"))
        });
        ctx.request_repaint();
    }

    fn handle_mesh_editor_ui_action(
        &mut self,
        action: MeshEditorAction,
        ctx: &egui::Context,
    ) -> bool {
        match action {
            MeshEditorAction::SwitchTab(tab) => {
                self.switch_editor_tab(tab, ctx);
                true
            }
            MeshEditorAction::SelectAll => {
                if self.document.scene.as_ref().is_some_and(|scene| {
                    self.document.edit_mode.select_all_visible_selections(scene)
                }) {
                    self.render.invalidation.selection_changed();
                    self.update_visible_selection_status();
                    ctx.request_repaint();
                }
                true
            }
            MeshEditorAction::InvertSelection => {
                if self
                    .document
                    .scene
                    .as_ref()
                    .is_some_and(|scene| self.document.edit_mode.invert_visible_selections(scene))
                {
                    self.render.invalidation.selection_changed();
                    self.update_visible_selection_status();
                    ctx.request_repaint();
                }
                true
            }
            MeshEditorAction::ClearSelection => {
                if self
                    .document
                    .scene
                    .as_ref()
                    .is_some_and(|scene| self.document.edit_mode.clear_visible_selections(scene))
                {
                    self.render.invalidation.selection_changed();
                    self.scene_ui.status_message = Some(
                        self.ui
                            .locale
                            .tr(crate::i18n::message_id!("sculpt-selection-cleared")),
                    );
                    ctx.request_repaint();
                }
                true
            }
            MeshEditorAction::ToggleLasso => {
                self.toggle_lasso_mode(ctx);
                true
            }
            MeshEditorAction::ToggleObject => {
                self.toggle_object_select_mode(ctx);
                true
            }
            MeshEditorAction::ToggleSculpt(kind) => {
                self.toggle_sculpt_tool(kind, ctx);
                true
            }
            MeshEditorAction::ToggleThroughMesh => {
                if self
                    .document
                    .edit_mode
                    .set_through_mesh(!self.document.edit_mode.through_mesh())
                {
                    self.render.invalidation.overlay_tools_changed();
                    self.scene_ui.status_message =
                        Some(if self.document.edit_mode.through_mesh() {
                            self.ui
                                .locale
                                .tr(crate::i18n::message_id!("sculpt-through-on"))
                        } else {
                            self.ui
                                .locale
                                .tr(crate::i18n::message_id!("sculpt-through-off"))
                        });
                    ctx.request_repaint();
                }
                true
            }
            MeshEditorAction::Undo => {
                self.apply_history_navigation(false, ctx);
                true
            }
            MeshEditorAction::Redo => {
                self.apply_history_navigation(true, ctx);
                true
            }
            MeshEditorAction::Done => {
                self.finish_mesh_edit_session(ctx);
                true
            }
            MeshEditorAction::Cancel => {
                self.cancel_mesh_edit_session(ctx);
                true
            }
            MeshEditorAction::Delete
            | MeshEditorAction::Crop
            | MeshEditorAction::Cut
            | MeshEditorAction::Separate
            | MeshEditorAction::CloseHoles => false,
        }
    }

    pub(super) fn update_visible_selection_status(&mut self) {
        self.scene_ui.status_message = self.document.scene.as_ref().map(|scene| {
            let faces = self.document.edit_mode.visible_selected_face_count(scene);
            let layers = self.document.edit_mode.visible_selected_layer_count(scene);
            if layers > 1 {
                self.ui.locale.tr_plural(
                    crate::i18n::message_id!("edit-selected-faces-across"),
                    &[],
                    &[("faces", faces), ("layers", layers)],
                )
            } else {
                self.ui.locale.tr_plural(
                    crate::i18n::message_id!("edit-selected-faces"),
                    &[],
                    &[("faces", faces)],
                )
            }
        });
    }

    /// Confirm the session: edits stay on the live scene, tool state and
    /// selection are cleared, undo history is kept, so Ctrl-Z still reverts
    /// individual mesh ops afterwards.
    fn finish_mesh_edit_session(&mut self, ctx: &egui::Context) {
        if !self.commit_sculpt_stroke(ctx) {
            if self.tools.sculpt.stroke.is_some() {
                self.tools.sculpt.finish_requested = true;
            }
            return;
        }
        if self.tools.sculpt.worker_has_pending_work() {
            self.tools.sculpt.finish_requested = true;
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("sculpt-finishing")),
            );
            ctx.request_repaint();
            return;
        }
        self.finish_mesh_edit_session_now(ctx);
    }

    pub(in crate::app) fn finish_mesh_edit_session_now(&mut self, ctx: &egui::Context) {
        self.tools.sculpt.disarm();
        self.document.edit_mode.finish_edit_session();
        self.document.discard_edit_metadata();
        self.document.mesh_selection_drag = None;
        self.render.invalidation.selection_changed();
        self.scene_ui.status_message = Some(
            self.ui
                .locale
                .tr(crate::i18n::message_id!("session-applied")),
        );
        ctx.request_repaint();
    }

    /// Revert the whole edit session to the captured baseline scene.
    fn cancel_mesh_edit_session(&mut self, ctx: &egui::Context) {
        self.abort_sculpt_stroke();
        self.tools.sculpt.disarm();
        let current_scene = self.document.scene.clone();
        let baseline = self.document.edit_mode.cancel_edit_session();
        self.document.mesh_selection_drag = None;
        let Some(baseline) = baseline else {
            self.render.invalidation.selection_changed();
            ctx.request_repaint();
            return;
        };
        self.commit_structural_scene(current_scene.as_deref(), baseline, ctx);
        self.document.restore_edit_metadata();
        self.scene_ui.status_message = Some(
            self.ui
                .locale
                .tr(crate::i18n::message_id!("session-reverted")),
        );
    }

    /// Undo (`redo == false`) or redo (`redo == true`) the last mesh edit and
    /// commit the resulting draft scene. Shared by the panel Undo button and
    /// the Ctrl+Z / Ctrl+Y viewport shortcuts.
    pub(in crate::app) fn apply_history_navigation(&mut self, redo: bool, ctx: &egui::Context) {
        // Finalize any in-flight sculpt drag first (as Done/Cancel do), so the
        // undo acts on a settled scene and the stroke's dabs are not dropped
        // when the coming scene swap invalidates the sculpt session.
        if !self.commit_sculpt_stroke(ctx) {
            if self.tools.sculpt.stroke.is_some() {
                self.tools.sculpt.pending_history = Some(redo);
            }
            return;
        }
        if self.tools.sculpt.worker_has_pending_work() {
            self.tools.sculpt.pending_history = Some(redo);
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("sculpt-finishing-history")),
            );
            ctx.request_repaint();
            return;
        }
        self.apply_history_navigation_now(redo, ctx);
    }

    pub(in crate::app) fn apply_history_navigation_now(&mut self, redo: bool, ctx: &egui::Context) {
        // Close the align hand-drag before the draft is cloned: `finish_align_drag`
        // snapshots the installed scene as its `before`, so closing it after the
        // swap records this undo as a new entry. The guard compares layer ids only,
        // so nothing rejects it, and history then disagrees with the live scene.
        self.finish_align_drag();
        let direction = if redo {
            HistoryDirection::Redo
        } else {
            HistoryDirection::Undo
        };
        if self
            .document
            .edit_mode
            .next_history_step(direction)
            .is_some_and(|step| step.kind == HistoryStepKind::Transfer)
        {
            self.commands.push_back(if redo {
                WorkspaceCommand::Redo {
                    scene: self.scene_key,
                }
            } else {
                WorkspaceCommand::Undo {
                    scene: self.scene_key,
                }
            });
            ctx.request_repaint();
            return;
        }
        let Some(scene) = self.document.scene.clone() else {
            return;
        };
        let paths = self.document.current_paths.clone();
        let mut draft = scene.as_ref().clone();
        let apply = if redo {
            apply_last_mesh_edit_redo_with_status(self, &mut draft, &paths)
        } else {
            apply_last_mesh_edit_undo_with_status(self, &mut draft, &paths)
        };
        if !apply.scene_changed {
            return;
        }
        self.commit_structural_scene(Some(scene.as_ref()), draft, ctx);
        // Here rather than at the call sites so Ctrl+Z gets it too: history can
        // revert the pose an align overlay describes.
        self.forget_align_fit(
            &self
                .ui
                .locale
                .tr(crate::i18n::message_id!("align-status-stepped")),
        );
    }
}

#[cfg(test)]
mod editor_tests;
