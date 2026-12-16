//! Test-only accessors on the edit controller and its selection set.

use occluview_core::{Scene, ScenePickHit};

use super::EditModeController;
use super::face_selection::FaceSelectionState;
use super::state::{EditModeState, LayerKey};

impl EditModeController {
    pub(in crate::edit_mode) fn state(&self) -> &EditModeState {
        &self.state
    }

    pub(in crate::edit_mode) fn active_layer(&self) -> Option<LayerKey> {
        self.state.active_layer()
    }

    pub(crate) fn undo_len(&self) -> usize {
        self.history.borrow().undo_len(self.history_scope)
    }

    pub(crate) fn select_face_hit(&mut self, scene: &Scene, hit: ScenePickHit) -> bool {
        self.select_face_hit_with_mode(scene, hit, false)
    }

    pub(in crate::edit_mode) fn selected_face_count(&self) -> usize {
        self.active_layer_id
            .and_then(|layer_id| self.selections.selection_for_layer(layer_id))
            .map_or(0, |selection| selection.selected_count())
    }

    pub(in crate::edit_mode) fn clear_face_selection(&mut self) -> bool {
        self.selections.clear_layer(self.active_layer_id)
    }

    pub(crate) fn select_all_faces(&mut self) -> bool {
        self.selections.select_all_layer(self.active_layer_id)
    }

    pub(in crate::edit_mode) fn invert_face_selection(&mut self) -> bool {
        self.selections.invert_layer(self.active_layer_id)
    }

    pub(in crate::edit_mode) fn total_selected_face_count(&self) -> usize {
        self.selections.total_selected_face_count()
    }

    pub(in crate::edit_mode) fn total_selected_layer_count(&self) -> usize {
        self.selections.total_selected_layer_count()
    }

    pub(in crate::edit_mode) fn visible_selections<'a>(
        &'a self,
        scene: &'a Scene,
    ) -> impl Iterator<Item = &'a FaceSelectionState> + 'a {
        self.selections.visible_selections(scene)
    }
}
