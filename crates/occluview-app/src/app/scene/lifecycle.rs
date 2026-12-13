//! Scene install, material update and clear, in the order document, tool,
//! camera and render state must change.

use super::super::{Scene, SceneContext};

impl SceneContext<'_> {
    pub(in crate::app) fn set_scene(&mut self, scene: Scene, reset_camera: bool) {
        self.document.begin_scene_install();
        // Commit the align drag: on Replace it is already `None`, on Append it
        // records the moved pose.
        self.abandon_align_drag();
        self.tools.bridge_split.cancel();
        self.tools.bridge_split_disc.disarm();
        self.tools.bridge_split_section.reset();
        self.document.sync_edit_mode_to_scene(&scene);
        // A structural scene swap reverts the geometry the persistent Sculpt session
        // was prepared over, without necessarily changing topology_id (a sculpt commit
        // preserves it), so drop the session and re-prepare on the next stroke.
        self.tools.sculpt.invalidate_session();
        self.document.install_scene_content(scene);
        self.enrol_align_arrivals();
        self.clear_live_viewport();
        self.render.drop_prepared_scene();
        // Preserving a view requires an existing camera. The first mesh in a
        // new pane must be framed even when automatic framing is disabled.
        if reset_camera || self.render.camera.is_none() {
            self.reset_camera_to_home();
        }
        self.render.invalidation.scene_geometry_changed();
        self.document.clear_mesh_selection_drag();
        self.render.rendered = None;
        // The align fit describes geometry that was just replaced.
        self.forget_align_fit(
            &self
                .ui
                .locale
                .tr(crate::i18n::message_id!("align-status-scan-changed")),
        );
        // Measurements are cleared: world anchors may dangle over replaced
        // geometry. Material-only updates keep them.
        self.tools.measure.clear_measurements();
        if !self.has_measurable_layer() {
            self.tools.measure.disarm();
        }
        if self.can_render_cut_view() {
            // Re-arm the cut plane: a planted disc holds a world plane and does
            // not survive a scene replace.
            if self.tools.cut_view.is_active() {
                self.tools.cut_view.enable();
            }
            self.tools.cut_view.mark_dirty();
        } else {
            self.tools.cut_view.disable();
        }
    }

    pub(in crate::app) fn update_scene_materials(&mut self, scene: Scene) {
        self.document.replace_scene_handle(scene);
        self.mark_scene_materials_changed();
    }

    /// The bookkeeping a material change needs, for a caller that already owns
    /// the live scene and mutated it in place.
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

    pub(in crate::app) fn clear_scene(&mut self) {
        // Overlay cleanup may edit the scene; detach this handle first.
        let scene = self.document.take_scene_for_clear();
        // The last layer can disappear while Align Meshes is armed; revoke its
        // pose and worker generation before a new scene can reuse the layer id.
        self.reset_align_state_for_scene_clear();
        drop(scene);
        // Revoke the persistent Sculpt worker before dropping the scene: a
        // background completion must not outlive this generation.
        self.tools.sculpt.invalidate_session();
        self.document.clear_scene_content();
        self.clear_live_viewport();
        self.render.drop_prepared_scene();
        self.document.clear_scene_paths();
        self.render.clear_camera_and_frame();
        self.document.finish_scene_clear();
        self.tools.bridge_split.cancel();
        self.tools.bridge_split_disc.disarm();
        self.tools.bridge_split_section.reset();
        self.tools.cut_view.disable();
        self.tools.measure.disarm();
        self.render.section_cache.clear();
    }
}
