//! Pushes camera, prepared scene, selection overlay and deviation colors to the live viewport.

use crate::app::SceneContext;
use crate::app::selection_overlay::{SelectionOverlayScene, selection_overlay_for_scene};
use crate::viewer::gpu_camera;

impl SceneContext<'_> {
    /// Push camera, scene, selection overlay and deviation colors to the live viewport.
    pub(super) fn sync_live_viewport(&mut self) {
        // A rebuild re-uploads scan colors, so the deviation map must be pushed again.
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

        let gpu_cam = gpu_camera(&cam, self.render.viewport_aspect);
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
                    rebuilt = viewport.sync_scene(&sources, &updates);
                    self.render.invalidation.consume_live_scene();
                }
                let repush_deviation =
                    (rebuilt && restore_deviation) || self.tools.align.overlay_push_pending;
                if self.render.invalidation.live_overlay_stale() {
                    if selection_overlay_visible {
                        let overlay = selection_overlay_for_scene(scene, &self.document.edit_mode);
                        let sources = overlay
                            .as_ref()
                            .map_or_else(Vec::new, SelectionOverlayScene::prepared_sources);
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
            && let Some(worker) = self.tools.sculpt.worker.as_ref()
        {
            worker.request_full_sync();
        }
        if repush_deviation {
            // A failed push leaves the request pending for the next frame that can write it.
            self.tools.align.overlay_push_pending = !self.push_overlay_colors();
        }
    }

    /// Drop the live viewport's prepared scene, selection overlay and sculpt cursor.
    /// Drop the selection overlay and brush cursor of the live pane; its layers stay.
    pub(in crate::app) fn clear_live_overlays(&self) {
        let Some(live_viewport) = self.render.live_viewport.as_ref() else {
            return;
        };
        if let Ok(mut viewport) = live_viewport.lock() {
            viewport.clear_overlays();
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
}
