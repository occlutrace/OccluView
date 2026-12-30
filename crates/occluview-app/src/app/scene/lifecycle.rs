//! Scene install, material refresh and clear.
//! `set_scene` tears down pose-owning tool state before the new scene arrives.

use std::sync::Arc;

use occluview_core::Scene;

use crate::app::SceneContext;

/// Whether both scenes hold the very same mesh in every layer, in order.
fn same_meshes(shown: &Scene, next: &Scene) -> bool {
    shown.meshes().len() == next.meshes().len()
        && shown
            .meshes()
            .iter()
            .zip(next.meshes())
            .all(|(shown, next)| Arc::ptr_eq(&shown.mesh, &next.mesh))
}

impl SceneContext<'_> {
    /// Install `scene` as the live document, clearing measurements and render caches
    /// and framing the camera when `reset_camera` is set or the pane has no camera.
    pub(in crate::app) fn set_scene(&mut self, scene: Scene, reset_camera: bool) {
        self.install_scene(scene, reset_camera, false);
    }

    /// Install `scene` after layers only moved. The GPU keeps its buffers and takes new
    /// matrices; a scene that does not hold the very same meshes is uploaded again.
    pub(in crate::app) fn set_posed_scene(&mut self, scene: Scene) {
        let keep_buffers = self
            .document
            .scene
            .as_deref()
            .is_some_and(|shown| same_meshes(shown, &scene));
        self.install_scene(scene, false, keep_buffers);
    }

    fn install_scene(&mut self, scene: Scene, reset_camera: bool, keep_buffers: bool) {
        self.document.begin_scene_install();
        self.finish_align_drag();
        self.tools.bridge_split.cancel();
        self.tools.bridge_split_disc.disarm();
        self.tools.bridge_split_section.reset();
        self.document.sync_edit_mode_to_scene(&scene);
        // A sculpt session survives a commit; a scene swap must drop it.
        self.tools.sculpt.invalidate_session();
        self.document.install_scene_content(scene);
        self.enrol_align_arrivals();
        if keep_buffers {
            self.clear_live_overlays();
        } else {
            self.clear_live_viewport();
        }
        self.render.drop_prepared_scene();
        self.render.section_cache.clear();
        if reset_camera || self.render.camera.is_none() {
            self.reset_camera_to_home();
        }
        self.render.invalidation.scene_geometry_changed();
        self.document.clear_mesh_selection_drag();
        self.render.rendered = None;
        self.forget_align_fit(
            &self
                .ui
                .locale
                .tr(crate::i18n::message_id!("align-status-scan-changed")),
        );
        self.tools.measure.clear_measurements();
        if !self.has_measurable_layer() {
            self.tools.measure.disarm();
        }
        if self.can_render_cut_view() {
            // Re-arm an active disc in follow mode for the new scene.
            if self.tools.cut_view.is_active() {
                self.tools.cut_view.enable();
            }
            self.tools.cut_view.mark_dirty();
        } else {
            self.tools.cut_view.disable();
        }
    }

    /// Install `scene` after a material change: sync edit mode, drop an
    /// in-progress selection drag and refresh the cut-view.
    pub(in crate::app) fn update_scene_materials(&mut self, scene: Scene) {
        self.document.replace_scene_handle(scene);
        self.mark_scene_materials_changed();
    }

    /// Bookkeeping for a material change when the caller already owns the live scene.
    pub(in crate::app) fn mark_scene_materials_changed(&mut self) {
        if let Some(scene) = self.document.scene.clone() {
            self.document.sync_edit_mode_to_scene(&scene);
        }
        self.render.invalidation.scene_geometry_changed();
        self.document.clear_mesh_selection_drag();
        if self.can_render_cut_view() {
            self.tools.cut_view.mark_dirty();
        } else {
            self.tools.cut_view.disable();
        }
    }

    /// Drop the live scene with its tool state, paths, camera and render caches.
    pub(in crate::app) fn clear_scene(&mut self) {
        let scene = self.document.take_scene_for_clear();
        self.reset_align_state_for_scene_clear();
        drop(scene);
        self.tools.sculpt.invalidate_session();
        self.document.clear_scene_content();
        self.clear_live_viewport();
        self.render.drop_prepared_scene();
        self.document.clear_scene_paths();
        self.render.clear_camera_and_frame();
        self.document.finish_scene_clear();
        self.teardown_bridge_split();
        self.tools.cut_view.disable();
        self.tools.measure.disarm();
        self.render.section_cache.clear();
    }
}

#[cfg(test)]
mod tests;
