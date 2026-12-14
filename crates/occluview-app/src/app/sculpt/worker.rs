//! Bridge from the frame thread to the persistent sculpt worker: polling, flushing
//! topology and vertex updates into the render targets, committing finished strokes,
//! and reporting terminal failures.

use std::sync::Arc;

use eframe::egui;
use occluview_core::{Mesh, SceneMeshId};
use occluview_render::{PreparedSceneTopology, SculptTopologyDelta};

use crate::app::state_document::taken_scene_mut;
use crate::app::state_ui::{AppErrorAction, AppErrorDialog};
use crate::app::SceneContext;
use crate::edit_mode::EditModeCommand;
use crate::i18n::LocaleManager;
use crate::sculpt::worker::{SculptCompletion, SculptFailure, SculptUpdate};

/// Result of pushing one sculpt delta into the render targets.
enum SculptFlushOutcome {
    Applied,
    Deferred,
    GpuRejected,
    NoTarget,
    WorkerGone,
}

fn describe_sculpt_failure(locale: &LocaleManager, failure: &SculptFailure) -> String {
    match failure {
        SculptFailure::WorkerPanicked { message } => locale.tr_with(
            crate::i18n::message_id!("sculpt-failure-worker-panicked"),
            &[("detail", message.as_str())],
        ),
        SculptFailure::Spawn { detail } => locale.tr_with(
            crate::i18n::message_id!("sculpt-failure-spawn"),
            &[("detail", detail.as_str())],
        ),
        SculptFailure::KernelPool { detail } => locale.tr_with(
            crate::i18n::message_id!("sculpt-failure-kernel-pool"),
            &[("detail", detail.as_str())],
        ),
        SculptFailure::MissingUndoBaseline => locale.text(crate::i18n::message_id!(
            "sculpt-failure-missing-undo-baseline"
        )),
        SculptFailure::ShadowPoisoned => {
            locale.text(crate::i18n::message_id!("sculpt-failure-shadow-poisoned"))
        }
        SculptFailure::ShadowShapeMismatch => {
            locale.text(crate::i18n::message_id!("sculpt-failure-shadow-shape"))
        }
        SculptFailure::InvalidVertexIndex => locale.text(crate::i18n::message_id!(
            "sculpt-failure-invalid-vertex-index"
        )),
        SculptFailure::WorkerStatePoisoned => locale.text(crate::i18n::message_id!(
            "sculpt-failure-worker-state-poisoned"
        )),
        SculptFailure::VertexCountChanged => locale.text(crate::i18n::message_id!(
            "sculpt-failure-vertex-count-changed"
        )),
        SculptFailure::TopologyRebuild { detail } => locale.tr_with(
            crate::i18n::message_id!("sculpt-failure-topology-rebuild"),
            &[("detail", detail.as_str())],
        ),
    }
}

impl SceneContext<'_> {
    /// Finish the edit session once a requested finish has no queued worker work.
    fn complete_pending_mesh_edit_session(&mut self, ctx: &egui::Context) {
        if !self.tools.sculpt.finish_requested || self.tools.sculpt.worker_has_pending_work() {
            return;
        }
        self.tools.sculpt.finish_requested = false;
        self.finish_mesh_edit_session_now(ctx);
    }

    fn retry_pending_sculpt_finish(&mut self, ctx: &egui::Context) {
        if self.tools.sculpt.finish_retry {
            let _ = self.commit_sculpt_stroke(ctx);
        }
    }

    /// Apply a pending undo or redo once the worker has no queued work.
    fn complete_pending_history_navigation(&mut self, ctx: &egui::Context) {
        let Some(redo) = self.tools.sculpt.pending_history else {
            return;
        };
        if self.tools.sculpt.worker_has_pending_work() {
            return;
        }
        self.tools.sculpt.pending_history = None;
        self.apply_history_navigation_now(redo, ctx);
    }

    /// Drain worker updates and commit completed strokes without blocking the viewport.
    pub(in crate::app) fn poll_sculpt_worker(&mut self, ctx: &egui::Context) {
        let Some(worker) = self.tools.sculpt.worker.as_ref() else {
            return;
        };
        let Ok((topology_deltas, completions, update)) = worker.take_ordered_outputs() else {
            if let Some(failure) = worker.take_error() {
                self.fail_sculpt_session(&failure, ctx);
            }
            ctx.request_repaint();
            return;
        };
        let updates = update.into_iter().collect::<Vec<_>>();
        let had_topology_deltas = !topology_deltas.is_empty();
        let had_updates = !updates.is_empty();
        let had_completions = !completions.is_empty();
        let error = worker.take_error();
        let needs_repaint = !worker.is_quiescent();
        let mut needs_full_sync = false;
        for delta in topology_deltas {
            if matches!(
                self.flush_sculpt_topology(delta),
                SculptFlushOutcome::GpuRejected | SculptFlushOutcome::Deferred
            ) {
                if let Some(worker) = self.tools.sculpt.worker.as_ref() {
                    worker.request_full_sync();
                }
                needs_full_sync = true;
                break;
            }
        }
        if needs_full_sync {
            self.flush_sculpt_update(SculptUpdate {
                touched: Vec::new(),
                full_sync: true,
            });
        } else {
            for update in updates {
                self.flush_sculpt_update(update);
            }
        }
        for completion in completions {
            let SculptCompletion {
                before,
                mesh,
                geometry_revision,
            } = completion;
            if !self.commit_sculpt_result(before, mesh, geometry_revision, ctx) {
                self.invalidate_sculpt_session_silent();
                break;
            }
        }
        // Apply valid output before surfacing a terminal worker failure.
        if let Some(failure) = error {
            self.fail_sculpt_session(&failure, ctx);
        }
        if had_topology_deltas || had_updates || had_completions {
            self.render.invalidation.request_redraw();
        }
        if needs_repaint || had_topology_deltas || had_updates || had_completions {
            ctx.request_repaint();
        }
        self.retry_pending_sculpt_finish(ctx);
        self.complete_pending_mesh_edit_session(ctx);
        self.complete_pending_history_navigation(ctx);
    }

    /// Clear the unsaved-stroke marker once the sculpt tool is idle: no open stroke,
    /// pending presses, preparation, worker output, pending finish or pending history step.
    pub(in crate::app) fn settle_sculpt_work_marker(&mut self) {
        if !self.document.unsaved_sculpt_stroke {
            return;
        }
        if self.tools.sculpt.is_busy() {
            return;
        }
        self.document.unsaved_sculpt_stroke = false;
    }

    /// Mark the cut view stale when the scene can render one.
    fn mark_sculpt_cut_view_dirty(&mut self) {
        if self.can_render_cut_view() {
            self.tools.cut_view.mark_dirty();
        }
    }

    fn flush_sculpt_topology(
        &mut self,
        delta: SculptTopologyDelta,
    ) -> SculptFlushOutcome {
        let Some(worker) = self.tools.sculpt.worker.as_ref() else {
            return SculptFlushOutcome::WorkerGone;
        };
        let topology = worker.topology;
        let mut has_target = false;
        let mut rejected = false;
        let mut deferred = false;
        if let Some(live_viewport) = self.render.live_viewport.as_ref() {
            match live_viewport.try_lock() {
                Ok(mut viewport) if viewport.has_prepared_scene() => {
                    has_target = true;
                    rejected |= viewport
                        .write_scene_sculpt_delta(&topology, &delta)
                        .is_none();
                }
                Ok(_) => {}
                Err(_) => deferred = true,
            }
        }
        if let (Some(offscreen), Some(prepared)) = (
            self.render.offscreen.as_ref(),
            self.render.prepared_scene.as_mut(),
        ) {
            has_target = true;
            rejected |= prepared
                .write_entry_sculpt_delta(offscreen.renderer(), &topology, &delta)
                .is_none();
        }
        if rejected {
            self.render.invalidation.sculpt_topology_changed();
            self.mark_sculpt_cut_view_dirty();
            SculptFlushOutcome::GpuRejected
        } else if deferred {
            SculptFlushOutcome::Deferred
        } else if has_target {
            self.mark_sculpt_cut_view_dirty();
            SculptFlushOutcome::Applied
        } else {
            SculptFlushOutcome::NoTarget
        }
    }

    /// Report a terminal worker failure, disarm the brush and drop the session.
    pub(in crate::app) fn fail_sculpt_session(
        &mut self,
        failure: &SculptFailure,
        ctx: &egui::Context,
    ) {
        let dialog = sculpt_failure_dialog(&self.ui.locale, failure);
        self.scene_ui.status_message = Some(dialog.summary.clone());
        self.ui.app_error = Some(dialog);
        self.tools.sculpt.disarm();
        self.invalidate_sculpt_session_silent();
        ctx.request_repaint();
    }

    fn flush_sculpt_update(&mut self, update: SculptUpdate) -> SculptFlushOutcome {
        let Some(worker) = self.tools.sculpt.worker.as_ref() else {
            return SculptFlushOutcome::WorkerGone;
        };
        let full_sync = update.full_sync;
        // Normalize ids before reading the shared shadow.
        let mut touched = update.touched;
        if !full_sync {
            touched.sort_unstable();
            touched.dedup();
        }
        let geometry = if full_sync {
            let Some(geometry) = worker.live_geometry() else {
                worker.restore_update(SculptUpdate { touched, full_sync });
                return SculptFlushOutcome::Deferred;
            };
            Some(geometry)
        } else {
            None
        };
        let shadow_arc = worker.shadow();
        let shadow = if full_sync {
            None
        } else {
            let Ok(shadow) = shadow_arc.try_read() else {
                worker.restore_update(SculptUpdate { touched, full_sync });
                return SculptFlushOutcome::Deferred;
            };
            Some(shadow)
        };
        let mut has_target = false;
        let mut rejected = false;
        if let Some(live_viewport) = self.render.live_viewport.as_ref() {
            let Ok(mut viewport) = live_viewport.try_lock() else {
                worker.restore_update(SculptUpdate { touched, full_sync });
                return SculptFlushOutcome::Deferred;
            };
            if viewport.has_prepared_scene() {
                has_target = true;
                let applied = if let Some((vertices, indices)) = geometry.as_ref() {
                    viewport
                        .write_scene_sculpt_geometry(&worker.topology, vertices, indices)
                        .is_some()
                } else {
                    viewport.write_scene_vertices_sparse(
                        &worker.topology,
                        shadow.as_ref().map_or(&[][..], |shadow| shadow.as_slice()),
                        &touched,
                    )
                };
                rejected |= !applied;
            }
        }
        if let (Some(offscreen), Some(prepared)) = (
            self.render.offscreen.as_ref(),
            self.render.prepared_scene.as_mut(),
        ) {
            has_target = true;
            let applied = if full_sync {
                prepared
                    .write_entry_sculpt_geometry(
                        offscreen.renderer(),
                        &worker.topology,
                        geometry.as_ref().map_or(&[], |(vertices, _)| vertices),
                        geometry.as_ref().map_or(&[], |(_, indices)| indices),
                    )
                    .is_some()
            } else {
                prepared.write_entry_vertices_sparse(
                    offscreen.renderer(),
                    &worker.topology,
                    shadow.as_ref().map_or(&[][..], |shadow| shadow.as_slice()),
                    &touched,
                )
            };
            rejected |= !applied;
        }
        if rejected {
            worker.request_full_sync();
            self.render.invalidation.sculpt_topology_changed();
            self.mark_sculpt_cut_view_dirty();
            SculptFlushOutcome::GpuRejected
        } else if has_target {
            self.mark_sculpt_cut_view_dirty();
            SculptFlushOutcome::Applied
        } else {
            SculptFlushOutcome::NoTarget
        }
    }

    /// Push uncommitted geometry into the prepared live viewport; `None` when a worker,
    /// geometry, target or lock is unavailable. `Some(false)` means the GPU rejected the write.
    pub(in crate::app) fn push_sculpt_shadow_live(&self) -> Option<bool> {
        let worker = self.tools.sculpt.worker.as_ref()?;
        let live_viewport = self.render.live_viewport.as_ref()?;
        let mut viewport = live_viewport.try_lock().ok()?;
        if !viewport.has_prepared_scene() {
            return None;
        }
        if !worker.has_uncommitted_geometry() {
            return Some(true);
        }
        let (vertices, indices) = worker.live_geometry()?;
        Some(
            viewport
                .write_scene_sculpt_geometry(&worker.topology, &vertices, &indices)
                .is_some(),
        )
    }

    /// Finish the drag: the worker builds the mesh off-thread and the next poll commits it.
    /// Returns `true` when no stroke is open or the worker accepted the finish. Returns
    /// `false` while retained samples or a rejected finish defer the stroke to a later poll,
    /// and when the worker is gone: that path drops the stroke, invalidates the session and
    /// reports it in the status line.
    pub(in crate::app) fn commit_sculpt_stroke(&mut self, ctx: &egui::Context) -> bool {
        let _ = self.flush_retained_sculpt_samples();
        if self
            .tools
            .sculpt
            .stroke
            .as_ref()
            .is_some_and(|stroke| !stroke.retained_samples.is_empty())
        {
            self.tools.sculpt.finish_retry = true;
            ctx.request_repaint();
            return false;
        }
        let Some(stroke) = self.tools.sculpt.stroke.take() else {
            self.tools.sculpt.finish_retry = false;
            return true;
        };
        let Some(worker) = self.tools.sculpt.worker.as_ref() else {
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("sculpt-worker-unavailable")),
            );
            self.invalidate_sculpt_session_silent();
            ctx.request_repaint();
            return false;
        };
        if !worker.finish_stroke() {
            // Preserve the drag and retry after queue pressure clears.
            self.tools.sculpt.stroke = Some(stroke);
            self.tools.sculpt.finish_retry = true;
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("sculpt-worker-unavailable")),
            );
            ctx.request_repaint();
            return false;
        }
        self.tools.sculpt.finish_retry = false;
        ctx.request_repaint();
        true
    }

    fn commit_sculpt_result(
        &mut self,
        before: Arc<Mesh>,
        sculpted: Arc<Mesh>,
        geometry_revision: u64,
        ctx: &egui::Context,
    ) -> bool {
        let Some(worker) = self.tools.sculpt.worker.as_ref() else {
            return false;
        };
        let layer_id = worker.layer_id;
        let topology_id = worker.topology_id;
        let world_to_local = worker.world_to_local;
        let committed_topology = PreparedSceneTopology::from_mesh(&sculpted);
        let committed_topology_id = sculpted.topology_id();
        let Some(scene) = self.document.scene.clone() else {
            return false;
        };
        let Some(entry) = scene.meshes().iter().find(|entry| entry.id() == layer_id) else {
            return false;
        };
        if entry.mesh.topology_id() != topology_id {
            return false;
        }
        let Some(token) = self.document.edit_mode.begin_layer_edit_with_snapshot(
            entry,
            before,
            EditModeCommand::Sculpt,
        ) else {
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("repair-edit-busy")),
            );
            return false;
        };
        drop(scene);
        if self.apply_sculpt_mesh_to_scene(layer_id, sculpted, ctx) {
            // Clicks captured while this stroke finished still target the same layer;
            // advance only their topology fence, since this commit succeeded.
            for pending in &mut self.tools.sculpt.pending_presses {
                if pending.layer_id == layer_id
                    && pending.topology_id == topology_id
                    && pending.world_to_local == world_to_local
                {
                    pending.topology_id = committed_topology_id;
                }
            }
            if let Some(worker) = self.tools.sculpt.worker.as_mut() {
                worker.topology_id = committed_topology_id;
                worker.topology = committed_topology;
                worker.mark_geometry_committed(geometry_revision);
            }
            let _ = self.document.edit_mode.finish_layer_edit_success(token);
            self.document.mark_mesh_edits_unsaved(layer_id);
            self.scene_ui.status_message = Some(if self.document.edit_mode.last_edit_undoable() {
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("sculpt-applied-undo"))
            } else {
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("sculpt-applied-locked"))
            });
            true
        } else {
            let _ = self
                .document
                .edit_mode
                .finish_layer_edit_error(token, "sculpt commit failed".to_string());
            false
        }
    }

    fn apply_sculpt_mesh_to_scene(
        &mut self,
        layer_id: SceneMeshId,
        mesh: Arc<Mesh>,
        ctx: &egui::Context,
    ) -> bool {
        let Some(mut scene_arc) = self.document.scene.take() else {
            return false;
        };
        {
            let scene = taken_scene_mut(&mut scene_arc);
            let Some(entry) = scene
                .meshes_mut()
                .iter_mut()
                .find(|entry| entry.id() == layer_id)
            else {
                self.document.scene = Some(scene_arc);
                return false;
            };
            entry.mesh = mesh;
        }
        self.document.edit_mode.sync_to_scene(&scene_arc);
        self.document.scene = Some(scene_arc);
        self.render.invalidation.scene_geometry_changed();
        // Alignment results measured on the old surface are stale.
        self.invalidate_alignment_for_geometry_changes(&[layer_id]);
        self.mark_sculpt_cut_view_dirty();
        ctx.request_repaint();
        true
    }
}

fn sculpt_failure_dialog(locale: &LocaleManager, failure: &SculptFailure) -> AppErrorDialog {
    let detail = describe_sculpt_failure(locale, failure);
    let title = locale.tr(crate::i18n::message_id!("sculpt-failed-title"));
    AppErrorDialog {
        title: title.clone(),
        summary: locale.tr_with(
            crate::i18n::message_id!("sculpt-worker-stopped"),
            &[("detail", detail.as_str())],
        ),
        details: format!("{title}\n\n{detail}"),
        action: AppErrorAction::None,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    /// A terminal failure outlives the status line; no later result can explain it.
    #[test]
    fn a_terminal_failure_raises_the_error_dialog() {
        use crate::i18n::LocaleManager;
        use crate::sculpt::worker::SculptFailure;

        let locale = LocaleManager::for_tests();
        let failure = SculptFailure::WorkerStatePoisoned;
        let dialog = super::sculpt_failure_dialog(&locale, &failure);

        assert_eq!(
            dialog.title,
            locale.tr(crate::i18n::message_id!("sculpt-failed-title"))
        );
        let detail = super::describe_sculpt_failure(&locale, &failure);
        assert!(
            dialog.summary.contains(&detail),
            "the summary must carry the typed reason: {}",
            dialog.summary
        );
        assert!(
            dialog.details.contains(&detail),
            "the copyable details must carry the failure for a case record"
        );
    }

    #[test]
    fn failure_details_use_the_localized_title() {
        use crate::i18n::LocaleManager;
        use crate::sculpt::worker::SculptFailure;

        let locale = LocaleManager::for_tests();
        let dialog =
            super::sculpt_failure_dialog(&locale, &SculptFailure::WorkerStatePoisoned);
        assert!(
            dialog.details.starts_with(&dialog.title),
            "details must start with the localized title"
        );
        assert!(
            !dialog.details.contains("Sculpt worker stopped"),
            "details must not hard-code an untranslated heading"
        );
    }
}
