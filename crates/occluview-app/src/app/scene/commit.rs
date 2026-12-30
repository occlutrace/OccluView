//! Scene commit helpers: source path reconciliation and structural scene installation.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use eframe::egui;
use occluview_core::{Scene, SceneMeshId};

use crate::app::{SceneContext, state_document::DocumentState};

/// Map each layer of `new_scene` to its source file by layer ID, then lineage root.
pub(in crate::app) fn reconcile_scene_paths(
    old_scene: &Scene,
    old_paths: &[PathBuf],
    new_scene: &Scene,
) -> Vec<PathBuf> {
    let mut paths_by_id = HashMap::with_capacity(old_scene.meshes().len());
    // A derived layer keeps its file after the source leaves.
    let mut paths_by_lineage_root = HashMap::with_capacity(old_scene.meshes().len());
    for (index, entry) in old_scene.meshes().iter().enumerate() {
        let path = old_paths.get(index).cloned().unwrap_or_default();
        paths_by_id.insert(entry.id(), path.clone());
        if !path.as_os_str().is_empty() {
            paths_by_lineage_root
                .entry(entry.export_source_layer_id())
                .or_insert(path);
        }
    }

    new_scene
        .meshes()
        .iter()
        .map(|entry| {
            let lineage_root = entry.export_source_layer_id();
            // An empty slot must not hide a later lineage path.
            let candidates = [entry.id(), lineage_root];
            first_non_empty_path(&paths_by_id, candidates)
                .or_else(|| first_non_empty_path(&paths_by_lineage_root, candidates))
                .cloned()
                .unwrap_or_default()
        })
        .collect()
}

fn first_non_empty_path(
    paths: &HashMap<SceneMeshId, PathBuf>,
    ids: [SceneMeshId; 2],
) -> Option<&PathBuf> {
    ids.into_iter()
        .find_map(|id| paths.get(&id).filter(|path| !path.as_os_str().is_empty()))
}

impl DocumentState {
    fn reconcile_paths_across_history(&mut self, old_scene: &Scene, draft: &Scene) -> Vec<PathBuf> {
        for (entry, path) in old_scene.meshes().iter().zip(&self.current_paths) {
            let leaves = !draft.meshes().iter().any(|kept| kept.id() == entry.id());
            if leaves && !path.as_os_str().is_empty() {
                self.departed_layer_paths.insert(entry.id(), path.clone());
            }
        }
        let mut paths = reconcile_scene_paths(old_scene, &self.current_paths, draft);
        for (entry, path) in draft.meshes().iter().zip(&mut paths) {
            if let Some(returned) = self.departed_layer_paths.remove(&entry.id())
                && path.as_os_str().is_empty()
            {
                *path = returned;
            }
        }
        paths
    }

    fn retain_unsaved_edit_layer_ids(&mut self, scene: &Scene) {
        let retained_ids: BTreeSet<_> = scene
            .meshes()
            .iter()
            .map(occluview_core::SceneMesh::id)
            .collect();
        self.unsaved_edit_layer_ids
            .retain(|id| retained_ids.contains(id));
    }
}

/// Whether a layer present in both scenes changed the scale of its source unit.
fn unit_scale_changed(previous: &Scene, draft: &Scene) -> bool {
    draft.meshes().iter().any(|layer| {
        previous.meshes().iter().any(|old| {
            old.id() == layer.id()
                && old.import_units().scale_to_mm.to_bits()
                    != layer.import_units().scale_to_mm.to_bits()
        })
    })
}

impl SceneContext<'_> {
    /// Install `draft` as the live scene, or clear when it is empty; `previous_scene`
    /// supplies source paths.
    pub(in crate::app) fn commit_structural_scene(
        &mut self,
        previous_scene: Option<&Scene>,
        draft: Scene,
        ctx: &egui::Context,
    ) {
        if draft.meshes().is_empty() {
            self.clear_scene();
            ctx.request_repaint();
            return;
        }

        let rescaled = previous_scene.is_some_and(|previous| unit_scale_changed(previous, &draft));
        let reconciled_paths = previous_scene.map_or_else(
            || vec![PathBuf::new(); draft.meshes().len()],
            |scene| self.document.reconcile_paths_across_history(scene, &draft),
        );
        self.document.retain_unsaved_edit_layer_ids(&draft);
        self.document.current_paths = reconciled_paths;
        // A layer scaled by a unit choice is far outside the view that framed it.
        self.set_scene(draft, rescaled);
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests;
