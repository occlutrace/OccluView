//! Cache and tool resync after a mesh transfer between scenes, keeping both sides consistent.

use occluview_core::SceneMeshId;

use crate::app::OccluViewApp;
use crate::app::workspace::id::SceneKey;
use crate::i18n::message_id;

impl OccluViewApp {
    /// Resets render caches in both scenes, updates contacts, align, sculpt, and cut view,
    /// and clears measurements only on `removed_from`.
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
                scene.render.drop_prepared_scene();
                scene.render.rendered = None;
                scene.render.section_cache.clear();
                scene.render.invalidation.scene_geometry_changed();
                scene.document.clear_mesh_selection_drag();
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
                    let reason = scene.ui.locale.tr(message_id!("align-status-scan-changed"));
                    scene.forget_align_fit(&reason);
                    // Paint on the scan that stays would show zones that are gone.
                    scene.clear_align_mask();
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
                if key != removed_from
                    && let Some(live) = scene.document.live_scene_mut()
                {
                    for entry in live.meshes_mut() {
                        if layer_ids.contains(&entry.id()) {
                            entry.clear_overlay();
                        }
                    }
                }
                if let Some(scene_data) = scene.document.scene.as_deref() {
                    scene.document.edit_mode.sync_after_transfer(scene_data);
                }
                if scene.has_measurable_layer() {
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
