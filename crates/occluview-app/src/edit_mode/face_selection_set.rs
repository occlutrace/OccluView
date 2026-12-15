//! Per-layer face marks keyed by layer id and mesh topology id; hidden, point-cloud
//! and empty layers are not selectable, though marks outlive hiding.

use std::collections::{hash_map::Entry, HashMap};

use occluview_core::{Camera, Scene, SceneMesh, SceneMeshId, ScenePickHit};
use occluview_mesh_edit::FaceSelection;

use super::face_selection::{is_selectable, FaceSelectionState, ScreenPolygonSelectionRequest};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct SelectionKey {
    layer_id: SceneMeshId,
    topology_id: u64,
}

/// An owned operation input for one visible, non-empty layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VisibleFaceSelection {
    pub(crate) layer_id: SceneMeshId,
    pub(crate) topology_id: u64,
    pub(crate) selection: FaceSelection,
}

#[derive(Default)]
pub(super) struct FaceSelectionSet {
    entries: HashMap<SelectionKey, FaceSelectionState>,
}

impl FaceSelectionSet {
    /// Drop marks whose layer is gone or whose topology or triangle count changed.
    pub(super) fn sync_to_scene(&mut self, scene: &Scene) {
        self.entries.retain(|key, selection| {
            scene
                .meshes()
                .iter()
                .any(|entry| matches_selection(entry, key, selection.triangle_count()))
        });
    }

    /// Selection for one pick hit, or `None` when the layer is not selectable or the
    /// triangle index is out of range.
    fn selection_for_hit(
        &mut self,
        scene: &Scene,
        hit: ScenePickHit,
    ) -> Option<&mut FaceSelectionState> {
        let entry = selectable_entry(scene, hit.layer_index, hit.layer_id)?;
        if hit.triangle_index >= entry.mesh.triangle_count() {
            return None;
        }
        self.ensure_for_entry(entry)
    }

    /// Mark or unmark the hit face; true when the hit names a selectable layer and an
    /// in-range triangle, whether or not a mark changed.
    pub(super) fn select_face_hit(
        &mut self,
        scene: &Scene,
        hit: ScenePickHit,
        unmark: bool,
    ) -> bool {
        let Some(selection) = self.selection_for_hit(scene, hit) else {
            return false;
        };
        selection.select_scene_hit(scene, hit, unmark).is_some()
    }

    /// Mark or unmark the component at `hit`; true when the component was resolved.
    pub(super) fn select_component_hit(
        &mut self,
        scene: &Scene,
        hit: ScenePickHit,
        unmark: bool,
    ) -> bool {
        let Some(selection) = self.selection_for_hit(scene, hit) else {
            return false;
        };
        selection
            .select_component_hit(scene, hit, unmark)
            .is_some()
    }

    /// Apply the outline to every selectable layer; true when at least one mark changed.
    pub(super) fn select_screen_polygon(
        &mut self,
        scene: &Scene,
        camera: &Camera,
        request: ScreenPolygonSelectionRequest<'_>,
    ) -> bool {
        let mut changed = false;
        for entry in scene.meshes() {
            if !is_selectable(entry) {
                continue;
            }
            let Some(selection) = self.ensure_for_entry(entry) else {
                continue;
            };
            changed |= selection
                .select_screen_polygon(scene, camera, request.clone())
                .unwrap_or(false);
        }
        changed
    }

    /// Clear marks on selectable layers; true when any mark was cleared.
    pub(super) fn clear_visible(&mut self, scene: &Scene) -> bool {
        let mut changed = false;
        for entry in scene.meshes().iter().filter(|entry| is_selectable(entry)) {
            if let Some(selection) = self.selection_for_entry_mut(entry) {
                changed |= selection.clear_selection();
            }
        }
        changed
    }

    #[cfg(test)]
    pub(super) fn clear_layer(&mut self, layer_id: Option<SceneMeshId>) -> bool {
        self.layer_entry_mut(layer_id)
            .is_some_and(|selection| selection.clear_selection())
    }

    #[cfg(test)]
    pub(super) fn select_all_layer(&mut self, layer_id: Option<SceneMeshId>) -> bool {
        self.layer_entry_mut(layer_id)
            .is_some_and(|selection| selection.select_all())
    }

    #[cfg(test)]
    pub(super) fn invert_layer(&mut self, layer_id: Option<SceneMeshId>) -> bool {
        self.layer_entry_mut(layer_id)
            .is_some_and(|selection| selection.invert_selection())
    }

    /// Select every face of every selectable layer; true when any mark changed.
    pub(super) fn select_all_visible(&mut self, scene: &Scene) -> bool {
        let mut changed = false;
        for entry in scene.meshes().iter().filter(|entry| is_selectable(entry)) {
            let Some(selection) = self.ensure_for_entry(entry) else {
                continue;
            };
            changed |= selection.select_all();
        }
        changed
    }

    /// Invert the marks of every selectable layer; true when any mark changed.
    pub(super) fn invert_visible(&mut self, scene: &Scene) -> bool {
        let mut changed = false;
        for entry in scene.meshes().iter().filter(|entry| is_selectable(entry)) {
            let Some(selection) = self.ensure_for_entry(entry) else {
                continue;
            };
            changed |= selection.invert_selection();
        }
        changed
    }

    #[cfg(test)]
    pub(super) fn total_selected_face_count(&self) -> usize {
        self.entries
            .values()
            .map(FaceSelectionState::selected_count)
            .sum()
    }

    #[cfg(test)]
    pub(super) fn total_selected_layer_count(&self) -> usize {
        self.entries
            .values()
            .filter(|selection| selection.selected_count() > 0)
            .count()
    }

    /// Entries with marks that still match a visible selectable layer, in unspecified order.
    pub(super) fn visible_selections<'a>(
        &'a self,
        scene: &'a Scene,
    ) -> impl Iterator<Item = &'a FaceSelectionState> + 'a {
        self.entries.iter().filter_map(move |(key, selection)| {
            (selection.selected_count() > 0
                && scene.meshes().iter().any(|entry| {
                    is_selectable(entry)
                        && matches_selection(entry, key, selection.triangle_count())
                }))
            .then_some(selection)
        })
    }

    pub(super) fn visible_selected_face_count(&self, scene: &Scene) -> usize {
        self.visible_selections(scene)
            .map(FaceSelectionState::selected_count)
            .sum()
    }

    pub(super) fn visible_selected_layer_count(&self, scene: &Scene) -> usize {
        self.visible_selections(scene).count()
    }

    /// One owned selection per visible selectable layer with marks, in scene order.
    /// The batch caller treats the first entry as the focus layer; stale triangle counts are skipped.
    pub(super) fn visible_selection_plan(&self, scene: &Scene) -> Vec<VisibleFaceSelection> {
        scene
            .meshes()
            .iter()
            .filter(|entry| is_selectable(entry))
            .filter_map(|entry| {
                let key = SelectionKey {
                    layer_id: entry.id(),
                    topology_id: entry.mesh.topology_id(),
                };
                let selection = self.entries.get(&key)?;
                (selection.selected_count() > 0
                    && entry.mesh.triangle_count() == selection.triangle_count())
                .then(|| VisibleFaceSelection {
                    layer_id: key.layer_id,
                    topology_id: key.topology_id,
                    selection: selection.to_face_selection(),
                })
            })
            .collect()
    }

    pub(super) fn selection_for_layer(&self, layer_id: SceneMeshId) -> Option<FaceSelection> {
        self.entries
            .iter()
            .find(|(key, _)| key.layer_id == layer_id)
            .map(|(_, selection)| selection.to_face_selection())
    }

    pub(super) fn clear_all(&mut self) {
        self.entries.clear();
    }

    /// Cached selection for `entry`, created on first use. `None` for hidden,
    /// point-cloud and empty layers; marks for another topology of that layer are dropped.
    pub(super) fn ensure_for_entry(
        &mut self,
        entry: &SceneMesh,
    ) -> Option<&mut FaceSelectionState> {
        if !is_selectable(entry) {
            return None;
        }
        let key = SelectionKey {
            layer_id: entry.id(),
            topology_id: entry.mesh.topology_id(),
        };
        self.entries
            .retain(|existing, _| existing.layer_id != key.layer_id || *existing == key);
        match self.entries.entry(key) {
            Entry::Occupied(selection) => Some(selection.into_mut()),
            Entry::Vacant(slot) => {
                let selection =
                    FaceSelectionState::empty_for_layer(entry.id(), entry.mesh.triangle_count())?;
                Some(slot.insert(selection))
            }
        }
    }

    #[cfg(test)]
    fn layer_entry_mut(
        &mut self,
        layer_id: Option<SceneMeshId>,
    ) -> Option<&mut FaceSelectionState> {
        let layer_id = layer_id?;
        self.entries
            .iter_mut()
            .find(|(key, _)| key.layer_id == layer_id)
            .map(|(_, selection)| selection)
    }

    fn selection_for_entry_mut(&mut self, entry: &SceneMesh) -> Option<&mut FaceSelectionState> {
        let key = SelectionKey {
            layer_id: entry.id(),
            topology_id: entry.mesh.topology_id(),
        };
        self.entries.get_mut(&key)
    }
}

fn matches_selection(entry: &SceneMesh, key: &SelectionKey, triangle_count: usize) -> bool {
    entry.id() == key.layer_id
        && entry.mesh.topology_id() == key.topology_id
        && entry.mesh.triangle_count() == triangle_count
}

fn selectable_entry(
    scene: &Scene,
    layer_index: usize,
    layer_id: SceneMeshId,
) -> Option<&SceneMesh> {
    scene
        .meshes()
        .get(layer_index)
        .filter(|entry| entry.id() == layer_id && is_selectable(entry))
}
