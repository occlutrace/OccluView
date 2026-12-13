use super::super::selection_overlay::selection_overlay_for_scene;
use super::super::{
    build_proj_matrix, build_view_matrix, camera_studio_light_dir, egui, AppErrorAction,
    AppErrorDialog, GpuCamera, SceneContext,
};

impl SceneContext<'_> {
    pub(in crate::app) fn sync_live_viewport(&mut self) {
        // A rebuild uploads the scan's own colours, so a live deviation map
        // has to be pushed again or it vanishes on the next scene change.
        let restore_deviation = self.align_overlay_is_up();
        let Some(live_viewport) = self.render.live_viewport.clone() else {
            return;
        };
        if self.render.camera.is_none() {
            self.reset_camera_to_home();
        }
        let Some(scene) = self.document.scene.as_ref() else {
            self.clear_live_viewport();
            self.render.invalidation.consume_redraw();
            return;
        };
        let bbox = self.effective_scene_bbox(scene);
        let Some(mut cam) = self.render.camera else {
            return;
        };
        cam.fit_clip_planes_to_bbox(bbox);

        let view = build_view_matrix(&cam);
        let proj = build_proj_matrix(&cam, self.render.viewport_aspect);
        let gpu_cam = GpuCamera::new(view, proj, camera_studio_light_dir(&cam), cam.eye());
        let clip_plane = self.active_viewport_clip_plane(bbox);
        let selection_overlay_visible = self.selection_overlay_visible();

        let (repush_deviation, scene_rebuilt) = match live_viewport.lock() {
            Ok(mut viewport) => {
                viewport.set_show_ghost(self.persistence.settings.show_cut_ghost);
                let scene_viewport_px = self.render.live_viewport_px.unwrap_or_else(|| {
                    [
                        u32::from(self.render.render_extent_px[0]),
                        u32::from(self.render.render_extent_px[1]),
                    ]
                });
                viewport.update_view(&gpu_cam, scene_viewport_px, clip_plane);
                let mut rebuilt = false;
                if self.render.invalidation.live_scene_stale() {
                    let sources = self.prepared_scene_sources(scene);
                    let updates = self.prepared_scene_updates(scene);
                    // Only a real rebuild re-uploads the scan's colours; a reconcile leaves them on the GPU.
                    rebuilt = viewport.sync_scene(&sources, &updates);
                    self.render.invalidation.consume_live_scene();
                }
                let repush_deviation =
                    (rebuilt && restore_deviation) || self.tools.align.deviation_push_pending;
                if self.render.invalidation.live_overlay_stale() {
                    if selection_overlay_visible {
                        let overlay = selection_overlay_for_scene(scene, &self.document.edit_mode);
                        let sources = overlay.as_ref().map_or_else(
                            Vec::new,
                            super::super::selection_overlay::SelectionOverlayScene::prepared_sources,
                        );
                        viewport.sync_selection_overlay(&sources);
                    } else {
                        viewport.sync_selection_overlay(&[]);
                    }
                    self.render.invalidation.consume_live_overlay();
                }
                self.render.invalidation.consume_redraw();
                (repush_deviation, rebuilt)
            }
            Err(e) => {
                tracing::warn!(error = ?e, "live viewport lock failed");
                (false, false)
            }
        };
        if scene_rebuilt
            && self
                .tools
                .sculpt
                .worker
                .as_ref()
                .is_some_and(|_| self.push_sculpt_shadow_live() != Some(true))
        {
            if let Some(worker) = self.tools.sculpt.worker.as_ref() {
                worker.request_full_sync();
            }
        }
        if repush_deviation {
            // A push needs a prepared scene; keep the request pending until one exists.
            self.tools.align.deviation_push_pending = !self.push_deviation_colors();
        }
    }

    pub(in crate::app) fn clear_live_viewport(&self) {
        let Some(live_viewport) = self.render.live_viewport.as_ref() else {
            return;
        };
        if let Ok(mut viewport) = live_viewport.lock() {
            viewport.clear();
        }
    }

    /// Clear the latched graphics fault and request a repaint. The latch means
    /// "stop feeding a broken device", not "the device is gone": a driver reset
    /// or recovered eGPU can leave it set on a working renderer, and this retry
    /// is the only recovery the UI offers; the next frame draws or re-raises it.
    pub(in crate::app) fn retry_gpu_after_fault(&mut self, ctx: &egui::Context) {
        // Clear the offscreen latch first: without a live viewport it is the only viewport.
        self.render.offscreen_failed = false;
        self.render.offscreen_retry_after = None;
        if let Some(live_viewport) = self.render.live_viewport.as_ref() {
            match live_viewport.lock() {
                Ok(mut viewport) => viewport.clear_gpu_fault(),
                Err(error) => {
                    tracing::warn!(?error, "live viewport lock failed while retrying graphics");
                    return;
                }
            }
        }
        tracing::info!("operator asked to resume drawing after a graphics fault");
        self.scene_ui.status_message = Some(
            self.ui
                .locale
                .tr(crate::i18n::message_id!("gpu-retry-status")),
        );
        self.render.invalidation.request_redraw();
        ctx.request_repaint();
    }

    /// Surface the live viewport's GPU error once per frame: status line always,
    /// dialog only when no other error is showing.
    pub(in crate::app) fn poll_gpu_errors(&mut self) -> bool {
        let Some(live_viewport) = self.render.live_viewport.as_ref() else {
            return false;
        };
        let error = match live_viewport.lock() {
            Ok(viewport) => viewport.take_gpu_error(),
            Err(e) => {
                tracing::warn!(error = ?e, "live viewport lock failed while polling GPU errors");
                return false;
            }
        };
        let Some(error) = error else {
            return false;
        };
        tracing::error!(gpu_error = %error, "surfacing GPU error to the operator");
        self.scene_ui.status_message = Some(
            self.ui
                .locale
                .tr(crate::i18n::message_id!("gpu-failed-status")),
        );
        if self.ui.app_error.is_none() {
            self.ui.app_error = Some(AppErrorDialog {
                title: self
                    .ui
                    .locale
                    .tr(crate::i18n::message_id!("gpu-failed-title")),
                summary: self
                    .ui
                    .locale
                    .tr(crate::i18n::message_id!("gpu-failed-summary")),
                details: format!("wgpu uncaptured error\n\n{error}"),
                action: AppErrorAction::RetryGraphics,
            });
        }
        true
    }
}
