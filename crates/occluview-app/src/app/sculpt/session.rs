//! Sculpt session preparation, teardown, and modified-wheel brush settings.

use std::sync::Arc;

use super::super::SceneContext;
use super::geometry::is_sculptable;
use super::stroke;
use super::stroke::apply_sculpt_wheel_settings;
use crate::sculpt::sculpt_tool::uniform_scale_factor;
use crate::sculpt::sculpt_worker::SculptWorker;
use eframe::egui;
use occluview_core::SceneMeshId;

impl SceneContext<'_> {
    /// Ensures a worker session: `true` when one is ready; otherwise starts preparation
    /// and returns `false` until it lands. A stale index, a mismatched layer, an unsculptable
    /// mesh, or a transform that is not a positive uniform scale also returns `false`.
    pub(super) fn ensure_sculpt_session_for_layer(
        &mut self,
        scene: &Arc<occluview_core::Scene>,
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
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("sculpt-nonuniform-scale")),
            );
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

    /// Prepares the edit layer in the background before the first brush press, falling
    /// back to the only sculptable layer when no session layer resolves.
    pub(in crate::app) fn prepare_armed_sculpt_session(&mut self) {
        let Some(scene) = self.document.scene.clone() else {
            return;
        };
        let target = self
            .document
            .edit_mode
            .session_layer_id()
            .and_then(|layer_id| {
                scene
                    .meshes()
                    .iter()
                    .position(|entry| entry.id() == layer_id)
            })
            .or_else(|| {
                let mut sculptable = scene.meshes().iter().enumerate().filter(|(_, entry)| {
                    is_sculptable(entry)
                });
                let first = sculptable.next().map(|(index, _)| index);
                first.filter(|_| sculptable.next().is_none())
            });
        if let Some(index) = target {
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
                self.scene_ui.status_message = Some(
                    self.ui
                        .locale
                        .tr(crate::i18n::message_id!("sculpt-nonuniform-scale")),
                );
            } else {
                self.scene_ui.status_message = Some(
                    self.ui
                        .locale
                        .tr(crate::i18n::message_id!("sculpt-preparing")),
                );
            }
        }
    }

    /// Installs a finished preparation when it still matches the open scene and session,
    /// otherwise drops pending presses. A failure is shown in the status line.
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
                self.scene_ui.status_message = Some(self.ui.locale.tr_with(
                    crate::i18n::message_id!("sculpt-failed"),
                    &[("detail", error.as_str())],
                ));
                ctx.request_repaint();
            }
        }
    }

    /// Stroke-in-flight marker read by the save, export, close, and scene-load guards.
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

    /// Drops the worker and the stroke marker, then invalidates sculpt topology.
    pub(super) fn invalidate_sculpt_session_silent(&mut self) {
        self.document.unsaved_sculpt_stroke = false;
        // Drop workers prepared from the pre-edit scene so a stale result cannot activate.
        self.tools.sculpt.invalidate_session();
        self.render.invalidation.sculpt_topology_changed();
    }

    /// Ctrl + wheel changes strength, Shift + wheel changes the radius; Ctrl wins when
    /// both are held. Returns `true` when the gesture is consumed, including while a
    /// finishing stroke owns the wheel.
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
        if self.tools.sculpt.is_busy() {
            return stroke::has_sculpt_settings_wheel(ctx, self.scene_key);
        }
        if !apply_sculpt_wheel_settings(ctx, self.scene_key, Some(kind)) {
            return false;
        }
        self.render.invalidation.overlay_tools_changed();
        ctx.request_repaint();
        true
    }
}
