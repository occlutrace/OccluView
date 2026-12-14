//! Render and tool state resync after layers move between scenes.

use occluview_core::SceneMeshId;

use crate::app::workspace::id::SceneKey;
use crate::app::OccluViewApp;

impl OccluViewApp {
    /// Drops render caches and tool state that referenced `layer_ids` in both scenes.
    /// Measurement points are cleared only on `removed_from`.
    pub(super) fn resync_scenes_after_transfer(
        &mut self,
        source: SceneKey,
        destination: SceneKey,
        removed_from: SceneKey,
        layer_ids: &[SceneMeshId],
    ) {
        let ctx = self.ui.repaint_ctx.clone();
        for key in [source, destination] {
            self.retain_scene_frame_until_next_pass(key);
        }
        for key in [source, destination] {
            if let Some(mut scene) = self.scene_context(key) {
                scene.render.prepared_scene = None;
                scene.render.prepared_selection_overlay = None;
                scene.render.rendered = None;
                scene.render.section_cache = occluview_mesh_edit::scene::SectionCache::new();
                scene.render.invalidation.scene_geometry_changed();
                scene.document.mesh_selection_drag = None;
                let contact_pair = scene.tools.contacts.pair();
                if contact_pair.is_some_and(|pair| {
                    layer_ids.contains(&pair.subject) || layer_ids.contains(&pair.antagonist)
                }) {
                    scene.close_contacts(&ctx);
                }
                let align_role_is_moved = layer_ids.iter().any(|id| {
                    scene.tools.align.tool.moving_layer() == Some(*id)
                        || scene.tools.align.tool.fixed_layer() == Some(*id)
                });
                for id in layer_ids {
                    scene.tools.align.tool.forget_layer(*id);
                }
                if align_role_is_moved {
                    let reason = scene
                        .ui
                        .locale
                        .tr(crate::i18n::message_id!("align-status-scan-changed"));
                    scene.forget_align_fit(&reason);
                    scene.tools.align.markings.clear();
                    scene.tools.align.brush.reset_target();
                }
                if scene
                    .tools
                    .sculpt
                    .worker
                    .as_ref()
                    .is_some_and(|worker| layer_ids.contains(&worker.layer_id))
                {
                    scene.tools.sculpt.invalidate_session();
                }
                if key == removed_from && scene.tools.cut_view.is_probe_linked() {
                    scene.tools.cut_view.disable();
                } else if scene.can_render_cut_view() {
                    scene.tools.cut_view.mark_dirty();
                } else if key == removed_from {
                    scene.tools.cut_view.disable();
                }
                if key != removed_from {
                    if let Some(live) = scene.document.live_scene_mut() {
                        for entry in live.meshes_mut() {
                            if layer_ids.contains(&entry.id()) {
                                entry.clear_overlay();
                            }
                        }
                    }
                }
                if let Some(scene_data) = scene.document.scene.as_deref() {
                    scene.document.edit_mode.sync_after_transfer(scene_data);
                }
                let has_measurable_layer = scene.document.scene.as_deref().is_some_and(|scene| {
                    scene
                        .meshes()
                        .iter()
                        .any(|layer| layer.visible && !layer.mesh.is_point_cloud())
                });
                if has_measurable_layer {
                    scene.enrol_align_arrivals();
                }
                if key == removed_from {
                    scene.tools.measure.clear_measurements();
                }
                ctx.request_repaint();
            }
        }
    }
}
