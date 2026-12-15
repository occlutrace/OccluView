//! Face-selection commands.

use occluview_core::{Camera, Scene, SceneMeshId, ScenePickHit};
use occluview_mesh_edit::FaceSelection;

use super::face_selection::ScreenPolygonSelectionRequest;
use super::face_selection_set::VisibleFaceSelection;
use super::EditModeController;

impl EditModeController {
    /// Select the face under `hit`, or clear it when `unmark` is set. Returns true when the
    /// hit names a selectable layer and an in-range triangle, even when the mark was already
    /// in that state; false while an edit is busy.
    pub(crate) fn select_face_hit_with_mode(
        &mut self,
        scene: &Scene,
        hit: ScenePickHit,
        unmark: bool,
    ) -> bool {
        if self.is_busy() {
            return false;
        }
        let applied = self.selections.select_face_hit(scene, hit, unmark);
        if applied {
            self.active_layer_id = Some(hit.layer_id);
        }
        applied
    }

    /// Select the connected component under `hit`, or clear it when `unmark` is set.
    /// Returns true when the hit resolved to a layer and a component, even when the marks
    /// did not change; false while an edit is busy.
    pub(crate) fn select_component_hit(
        &mut self,
        scene: &Scene,
        hit: ScenePickHit,
        unmark: bool,
    ) -> bool {
        if self.is_busy() {
            return false;
        }
        let applied = self.selections.select_component_hit(scene, hit, unmark);
        if applied {
            self.active_layer_id = Some(hit.layer_id);
        }
        applied
    }

    /// Layer most recently entered for editing or clicked; lasso and the All, Invert and
    /// Clear commands leave it unchanged; finish, cancel, clear, or a dropped layer returns `None`.
    pub(crate) fn selected_layer_id(&self) -> Option<SceneMeshId> {
        self.active_layer_id
    }

    /// Marks cached for `layer_id`, or `None` when no entry is cached.
    pub(crate) fn selected_faces_for_layer(
        &self,
        layer_id: SceneMeshId,
    ) -> Option<FaceSelection> {
        self.selections.selection_for_layer(layer_id)
    }

    /// Clear marks on selectable layers; true when any mark was cleared, false while busy.
    pub(crate) fn clear_visible_selections(&mut self, scene: &Scene) -> bool {
        if self.is_busy() {
            return false;
        }
        self.selections.clear_visible(scene)
    }

    /// Select every face of every selectable layer; true when any mark changed, false while busy.
    pub(crate) fn select_all_visible_selections(&mut self, scene: &Scene) -> bool {
        if self.is_busy() {
            return false;
        }
        self.selections.select_all_visible(scene)
    }

    /// Invert marks on selectable layers; true when any mark changed, false while busy.
    pub(crate) fn invert_visible_selections(&mut self, scene: &Scene) -> bool {
        if self.is_busy() {
            return false;
        }
        self.selections.invert_visible(scene)
    }

    /// Marked faces on visible selectable layers.
    pub(crate) fn visible_selected_face_count(&self, scene: &Scene) -> usize {
        self.selections.visible_selected_face_count(scene)
    }

    /// Visible selectable layers with at least one mark.
    pub(crate) fn visible_selected_layer_count(&self, scene: &Scene) -> usize {
        self.selections.visible_selected_layer_count(scene)
    }

    /// Owned marks per visible selectable layer with marks, in scene order; stale counts skipped.
    pub(crate) fn visible_selection_plan(&self, scene: &Scene) -> Vec<VisibleFaceSelection> {
        self.selections.visible_selection_plan(scene)
    }

    /// Apply one lasso or marquee outline to every visible, selectable mesh layer.
    /// Returns whether any face changed; false while an edit is busy.
    pub(crate) fn select_faces_in_screen_polygon(
        &mut self,
        scene: &Scene,
        camera: &Camera,
        request: ScreenPolygonSelectionRequest<'_>,
    ) -> bool {
        if self.is_busy() {
            return false;
        }
        self.selections
            .select_screen_polygon(scene, camera, request)
    }
}
