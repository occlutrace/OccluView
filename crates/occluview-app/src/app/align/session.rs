//! Align session commit and rollback: Cancel restores every scan to its session
//! pose as one undo step, or refuses while another edit owns history; Done keeps
//! the poses and commits an open drag first.

use eframe::egui;
use glam::Affine3A;

use occluview_core::{SceneMesh, SceneMeshId};

use crate::edit_mode::EditModeCommand;

use super::super::SceneContext;

impl SceneContext<'_> {
    /// Restore every scan to its session pose and disarm the tool. A refused
    /// history step keeps the session open for a retry.
    pub(in crate::app) fn cancel_align_session(&mut self, ctx: &egui::Context) {
        let Some(restored) = self.restore_session_poses() else {
            self.abandon_align_jobs();
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("repair-edit-busy")),
            );
            ctx.request_repaint();
            return;
        };
        self.discard_align_drag();
        self.disarm_align_tool(ctx);
        self.scene_ui.status_message = Some(if restored {
            self.ui
                .locale
                .tr(crate::i18n::message_id!("align-session-canceled"))
        } else {
            self.ui
                .locale
                .tr(crate::i18n::message_id!("align-session-closed"))
        });
    }

    /// Keep the current poses and disarm the tool, reporting a running job, kept
    /// poses, or a close with neither.
    pub(in crate::app) fn finish_align_session(&mut self, ctx: &egui::Context) {
        let moved = self.align_session_moved();
        let running = self
            .tools
            .align
            .worker
            .as_ref()
            .is_some_and(crate::align::worker::AlignWorker::is_busy);
        self.disarm_align_tool(ctx);
        self.scene_ui.status_message = Some(match (running, moved) {
            (true, _) => self
                .ui
                .locale
                .tr(crate::i18n::message_id!("align-session-closed-running")),
            (false, true) => self
                .ui
                .locale
                .tr(crate::i18n::message_id!("align-session-kept")),
            (false, false) => self
                .ui
                .locale
                .tr(crate::i18n::message_id!("align-session-closed")),
        });
    }

    /// Whether any live layer's pose differs from its session pose or has none
    /// recorded; false without a scene.
    pub(super) fn align_session_moved(&self) -> bool {
        let Some(scene) = self.document.scene.as_ref() else {
            return false;
        };
        scene.meshes().iter().any(|entry| {
            self.session_pose_of(entry.id())
                .is_none_or(|pose| entry.transform != pose)
        })
    }

    /// Enrol layers added mid-session at their arrival pose.
    pub(in crate::app) fn enrol_align_arrivals(&mut self) {
        if !self.tools.align.tool.is_armed() {
            return;
        }
        let Some(scene) = self.document.scene.clone() else {
            return;
        };
        for entry in scene.meshes() {
            if self.session_pose_of(entry.id()).is_none() {
                self.tools
                    .align
                    .session_poses
                    .push((entry.id(), entry.transform));
            }
        }
    }

    fn session_pose_of(&self, layer: SceneMeshId) -> Option<Affine3A> {
        self.tools
            .align
            .session_poses
            .iter()
            .find(|(id, _)| *id == layer)
            .map(|(_, pose)| *pose)
    }

    /// Restore every layer to its session pose as one undo step.
    /// `None` when the edit controller refuses, `Some(false)` when nothing moved.
    fn restore_session_poses(&mut self) -> Option<bool> {
        if !self.align_session_moved() {
            return Some(false);
        }
        let Some(scene) = self.document.scene.clone() else {
            return Some(false);
        };
        let mut next = scene.as_ref().clone();
        let Some(focus) = next.meshes().first().map(SceneMesh::id) else {
            return Some(false);
        };
        let token =
            self.document
                .edit_mode
                .begin_scene_edit(&next, focus, EditModeCommand::MoveLayer)?;
        self.discard_align_drag();
        let mut restored = Vec::new();
        for entry in next.meshes_mut() {
            if let Some(pose) = self.session_pose_of(entry.id()) {
                if entry.transform != pose {
                    entry.transform = pose;
                    restored.push(entry.id());
                }
            }
        }
        self.document
            .edit_mode
            .finish_scene_edit_success(token, &next);
        self.set_scene(next, false);
        for layer in restored {
            self.document.mark_mesh_edits_unsaved(layer);
        }
        Some(true)
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod session_tests;
