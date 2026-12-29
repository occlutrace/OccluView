//! Sculpt session preparation, teardown, and modified-wheel brush settings.

use std::sync::Arc;

use eframe::egui;
use occluview_core::{Scene, SceneMeshId};

use crate::sculpt::tool::{SculptPreparationError, is_sculptable, uniform_scale_factor};
use crate::sculpt::worker::SculptWorker;

use super::super::SceneContext;
use super::wheel::{self, apply_sculpt_wheel_settings};

impl SceneContext<'_> {
    /// Ensures a worker session, starting preparation if needed; `false` for a stale
    /// index, wrong layer, unsculptable mesh or non-uniform scale.
    pub(super) fn ensure_sculpt_session_for_layer(
        &mut self,
        scene: &Arc<Scene>,
        index: usize,
        layer_id: SceneMeshId,
    ) -> bool {
        let Some(entry) = scene.meshes().get(index) else {
            return false;
        };
        if entry.id() != layer_id {
            return false;
        }
        if uniform_scale_factor(&entry.transform).is_none() {
            self.set_nonuniform_scale_status();
            return false;
        }
        if !is_sculptable(entry) {
            return false;
        }
        if self
            .tools
            .sculpt
            .session_matches(layer_id, entry.mesh.topology_id())
        {
            return true;
        }
        self.tools
            .sculpt
            .queue_preparation(Arc::clone(scene), index)
    }

    /// Prepares the edit layer in the background before the first brush press.
    pub(in crate::app) fn prepare_armed_sculpt_session(&mut self) {
        let Some(scene) = self.document.scene.clone() else {
            return;
        };
        let Some(index) = self.armed_sculpt_target_index(&scene) else {
            return;
        };
        if self
            .tools
            .sculpt
            .queue_preparation(Arc::clone(&scene), index)
        {
            self.scene_ui.status_message = None;
        } else if scene
            .meshes()
            .get(index)
            .is_some_and(|entry| uniform_scale_factor(&entry.transform).is_none())
        {
            self.set_nonuniform_scale_status();
        } else {
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("sculpt-preparing")),
            );
        }
    }

    /// Whether the armed brush's target layer carries a non-uniform scale.
    pub(super) fn armed_sculpt_scale_blocked(&self) -> bool {
        let Some(scene) = self.document.scene.as_ref() else {
            return false;
        };
        let Some(index) = self.armed_sculpt_target_index(scene) else {
            return false;
        };
        scene
            .meshes()
            .get(index)
            .is_some_and(|entry| uniform_scale_factor(&entry.transform).is_none())
    }

    fn armed_sculpt_target_index(&self, scene: &Scene) -> Option<usize> {
        self.document
            .edit_mode
            .session_layer_id()
            .and_then(|layer_id| {
                scene
                    .meshes()
                    .iter()
                    .position(|entry| entry.id() == layer_id)
            })
            .or_else(|| {
                let mut sculptable = scene
                    .meshes()
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| is_sculptable(entry));
                let first = sculptable.next().map(|(index, _)| index);
                first.filter(|_| sculptable.next().is_none())
            })
    }

    /// Installs a finished preparation matching the open scene and session, else drops
    /// pending presses; failures go to the status line.
    pub(in crate::app) fn poll_sculpt_preparation(&mut self, ctx: &egui::Context) {
        let Some(result) = self.tools.sculpt.poll_preparation() else {
            return;
        };
        match result {
            Ok(session) => {
                let valid = self.document.scene.as_ref().is_some_and(|scene| {
                    scene.meshes().iter().any(|entry| {
                        entry.id() == session.layer_id
                            && entry.mesh.topology_id() == session.topology_id
                    })
                });
                if valid && self.document.edit_mode.has_active_session() {
                    self.tools.sculpt.worker = Some(SculptWorker::spawn(session));
                    if self.tools.sculpt.armed.is_some() {
                        self.scene_ui.status_message = None;
                    }
                    self.render.invalidation.overlay_tools_changed();
                    ctx.request_repaint();
                } else {
                    self.tools.sculpt.pending_presses.clear();
                }
            }
            Err(error) => {
                self.tools.sculpt.pending_presses.clear();
                let detail = match error {
                    SculptPreparationError::Prepare(detail) => detail,
                    SculptPreparationError::WorkerStopped => self
                        .ui
                        .locale
                        .tr(crate::i18n::message_id!("sculpt-prepare-worker-stopped")),
                };
                self.scene_ui.status_message = Some(self.ui.locale.tr_with(
                    crate::i18n::message_id!("sculpt-failed"),
                    &[("detail", detail.as_str())],
                ));
                ctx.request_repaint();
            }
        }
    }

    pub(in crate::app) fn sculpt_has_live_work(&self) -> bool {
        self.document.unsaved_sculpt_stroke
    }

    /// Drop any in-flight stroke, reverting uncommitted dabs to the committed scene.
    pub(in crate::app) fn abort_sculpt_stroke(&mut self) {
        self.tools.sculpt.pending_presses.clear();
        let had_stroke = self.tools.sculpt.stroke.take().is_some();
        let had_pending = self.tools.sculpt.worker_has_pending_work();
        if had_stroke || had_pending {
            self.invalidate_sculpt_session_silent();
        }
    }

    pub(super) fn invalidate_sculpt_session_silent(&mut self) {
        self.document.unsaved_sculpt_stroke = false;
        self.tools.sculpt.invalidate_session();
        self.render.invalidation.sculpt_topology_changed();
        self.render.invalidation.selection_changed();
    }

    /// Ctrl + wheel changes strength, Shift + wheel the radius (Ctrl wins); returns
    /// whether the gesture is consumed.
    pub(in crate::app) fn adjust_sculpt_brush_from_wheel(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
    ) -> bool {
        let over_viewport = ctx
            .input(|input| input.pointer.hover_pos())
            .is_some_and(|point| self.viewport_press_owned(ctx, response, point));
        let Some(kind) = self.tools.sculpt.armed else {
            return false;
        };
        if !over_viewport || !self.document.edit_mode.has_active_session() {
            return false;
        }
        if self.tools.sculpt.stroke.is_some() || !self.tools.sculpt.pending_presses.is_empty() {
            return false;
        }
        // A finishing stroke still owns the wheel until its history lands.
        if self.tools.sculpt.worker_has_pending_work()
            || self.tools.sculpt.finish_requested
            || self.tools.sculpt.finish_retry
            || self.tools.sculpt.pending_history.is_some()
        {
            return wheel::claim_modified_sculpt_wheel(ctx, self.scene_key);
        }
        if !apply_sculpt_wheel_settings(ctx, self.scene_key, Some(kind)) {
            return false;
        }
        self.render.invalidation.overlay_tools_changed();
        ctx.request_repaint();
        true
    }

    fn set_nonuniform_scale_status(&mut self) {
        self.scene_ui.status_message = Some(
            self.ui
                .locale
                .tr(crate::i18n::message_id!("sculpt-nonuniform-scale")),
        );
    }
}
