use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use eframe::egui;
use occluview_core::{Scene, SceneMeshId};

use crate::app::{SceneContext, state_document::DocumentState};

/// Map each layer of `new_scene` to its source file recorded in `old_paths`,
/// matching by layer ID, then by lineage root. A recorded empty path counts as
/// no file, so the layer falls back to its root or gets an empty path.
pub(in crate::app) fn reconcile_scene_paths(
    old_scene: &Scene,
    old_paths: &[PathBuf],
    new_scene: &Scene,
) -> Vec<PathBuf> {
    let mut paths_by_id = HashMap::with_capacity(old_scene.meshes().len());
    // Path per lineage root: a derived layer keeps its file after the source leaves.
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

/// First recorded path for `ids` in order, skipping empty slots.
fn first_non_empty_path<'a>(
    paths: &'a HashMap<SceneMeshId, PathBuf>,
    ids: [SceneMeshId; 2],
) -> Option<&'a PathBuf> {
    ids.into_iter()
        .find_map(|id| paths.get(&id).filter(|path| !path.as_os_str().is_empty()))
}

impl DocumentState {
    /// Reconcile paths, keeping the file of each dropped layer for history
    /// restore and restoring it when the layer comes back with no other path.
    fn reconcile_paths_across_history(&mut self, old_scene: &Scene, draft: &Scene) -> Vec<PathBuf> {
        for (entry, path) in old_scene.meshes().iter().zip(&self.current_paths) {
            let leaves = !draft.meshes().iter().any(|kept| kept.id() == entry.id());
            if leaves && !path.as_os_str().is_empty() {
                self.departed_layer_paths
                    .insert(entry.id(), path.clone());
            }
        }
        let mut paths = reconcile_scene_paths(old_scene, &self.current_paths, draft);
        for (entry, path) in draft.meshes().iter().zip(&mut paths) {
            if let Some(returned) = self.departed_layer_paths.remove(&entry.id()) {
                if path.as_os_str().is_empty() {
                    *path = returned;
                }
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

impl SceneContext<'_> {
    /// Install `draft` as the live scene, or clear the scene and its recorded
    /// source paths when it is empty. `previous_scene` is the scene `draft` was
    /// derived from: its paths carry over by layer ID or lineage root, and `None`
    /// gives every layer an empty path.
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

        let reconciled_paths = previous_scene.map_or_else(
            || vec![PathBuf::new(); draft.meshes().len()],
            |scene| self.document.reconcile_paths_across_history(scene, &draft),
        );
        self.document.retain_unsaved_edit_layer_ids(&draft);
        self.document.current_paths = reconciled_paths;
        self.set_scene(draft, false);
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;
    use glam::Vec3;
    use occluview_core::{Mesh, SceneMesh, Vertex};

    fn vertex(x: f32, y: f32, z: f32) -> Vertex {
        Vertex::at(Vec3::new(x, y, z))
    }

    fn named_layer(name: &str) -> SceneMesh {
        let mesh = Mesh::new(
            Some(name.to_string()),
            vec![vertex(0.0, 0.0, 0.0), vertex(1.0, 0.0, 0.0), vertex(0.0, 1.0, 0.0)],
            vec![0, 1, 2],
        )
        .expect("the fixture's fixed triangle list is a valid mesh");
        SceneMesh::new(mesh)
    }

    fn scene_with_layers(layers: impl IntoIterator<Item = SceneMesh>) -> Scene {
        let mut scene = Scene::new();
        for layer in layers {
            scene.add(layer);
        }
        scene
    }

    #[test]
    fn a_layer_restored_by_history_keeps_its_source_path() {
        let lower = named_layer("Lower");
        let upper = named_layer("Upper");
        let both = scene_with_layers([lower, upper.clone()]);
        let only_upper = scene_with_layers([upper]);
        let paths = vec![PathBuf::from("lower.stl"), PathBuf::from("upper.stl")];
        let mut app = crate::app::app_test_support::test_app("departed-layer-path");
        let ctx = egui::Context::default();
        let mut context = app.active_context().expect("live test scene");
        context.document.scene = Some(std::sync::Arc::new(both.clone()));
        context.document.current_paths.clone_from(&paths);

        context.commit_structural_scene(Some(&both), only_upper.clone(), &ctx);
        assert_eq!(context.document.current_paths, paths[1..]);

        context.commit_structural_scene(Some(&only_upper), both, &ctx);
        assert_eq!(context.document.current_paths, paths);
        assert!(context.document.departed_layer_paths.is_empty());
    }

    #[test]
    fn a_structural_commit_drops_unsaved_edits_of_removed_layers() {
        let kept = named_layer("Kept");
        let removed = named_layer("Removed");
        let kept_id = kept.id();
        let removed_id = removed.id();
        let scene = scene_with_layers([kept.clone(), removed]);
        let draft = scene_with_layers([kept]);
        let mut app = crate::app::app_test_support::test_app("unsaved-edit-retention");
        let ctx = egui::Context::default();
        let mut context = app.active_context().expect("live test scene");
        context.document.scene = Some(std::sync::Arc::new(scene.clone()));
        context.document.current_paths = vec![PathBuf::new(); scene.meshes().len()];
        context
            .document
            .unsaved_edit_layer_ids
            .extend([kept_id, removed_id]);

        context.commit_structural_scene(Some(&scene), draft, &ctx);

        assert_eq!(
            context.document.unsaved_edit_layer_ids,
            BTreeSet::from([kept_id]),
            "a removed layer must not stay marked as an unsaved edit"
        );
    }

    #[test]
    fn inserting_part_in_middle_preserves_retained_ids_and_gives_new_id_empty_path() {
        let lower = named_layer("Lower");
        let upper = named_layer("Upper");
        let prep = named_layer("Prep");
        let part_b = named_layer("Part B");
        let old_scene = scene_with_layers([lower.clone(), upper.clone(), prep.clone()]);
        let new_scene = scene_with_layers([lower, part_b, upper, prep]);
        let old_paths = vec![
            PathBuf::from("/cases/lower.stl"),
            PathBuf::from("/cases/upper.stl"),
            PathBuf::from("/cases/prep.stl"),
        ];

        let reconciled = reconcile_scene_paths(&old_scene, &old_paths, &new_scene);

        assert_eq!(
            reconciled,
            vec![
                PathBuf::from("/cases/lower.stl"),
                PathBuf::new(),
                PathBuf::from("/cases/upper.stl"),
                PathBuf::from("/cases/prep.stl"),
            ]
        );
    }

    #[test]
    fn removing_and_reordering_layers_maps_paths_by_stable_id() {
        let lower = named_layer("Lower");
        let upper = named_layer("Upper");
        let prep = named_layer("Prep");
        let old_scene = scene_with_layers([lower.clone(), upper, prep.clone()]);
        let new_scene = scene_with_layers([prep, lower]);
        let old_paths = vec![
            PathBuf::from("/cases/lower.stl"),
            PathBuf::from("/cases/upper.stl"),
            PathBuf::from("/cases/prep.stl"),
        ];

        let reconciled = reconcile_scene_paths(&old_scene, &old_paths, &new_scene);

        assert_eq!(
            reconciled,
            vec![
                PathBuf::from("/cases/prep.stl"),
                PathBuf::from("/cases/lower.stl"),
            ]
        );
    }

    #[test]
    fn structural_undo_and_redo_share_the_same_reconciliation_helper() {
        let lower = named_layer("Lower");
        let split_part = named_layer("Split Part");
        let baseline = scene_with_layers([lower.clone()]);
        let split = scene_with_layers([lower, split_part]);
        let baseline_paths = vec![PathBuf::from("/cases/lower.stl")];

        let redo_paths = reconcile_scene_paths(&baseline, &baseline_paths, &split);
        let undo_paths = reconcile_scene_paths(&split, &redo_paths, &baseline);
        let redo_again_paths = reconcile_scene_paths(&baseline, &undo_paths, &split);

        assert_eq!(
            redo_paths,
            vec![PathBuf::from("/cases/lower.stl"), PathBuf::new()]
        );
        assert_eq!(undo_paths, vec![PathBuf::from("/cases/lower.stl")]);
        assert_eq!(redo_again_paths, redo_paths);
    }

    #[test]
    fn derived_layer_keeps_the_source_export_path() {
        let source = named_layer("Source");
        let derived = named_layer("Source part").with_source_layer_id(source.id());
        let old_scene = scene_with_layers([source.clone()]);
        let new_scene = scene_with_layers([source, derived]);
        let old_paths = vec![PathBuf::from("/cases/source.stl")];

        assert_eq!(
            reconcile_scene_paths(&old_scene, &old_paths, &new_scene),
            vec![
                PathBuf::from("/cases/source.stl"),
                PathBuf::from("/cases/source.stl"),
            ]
        );
    }

    #[test]
    fn an_empty_slot_falls_through_to_the_lineage_root() {
        let source = named_layer("Source");
        let derived = named_layer("Source part").with_source_layer_id(source.id());
        let old_scene = scene_with_layers([source]);
        let new_scene = scene_with_layers([derived]);
        let old_paths = vec![PathBuf::from("/cases/source.stl")];

        assert_eq!(
            reconcile_scene_paths(&old_scene, &old_paths, &new_scene),
            vec![PathBuf::from("/cases/source.stl")],
            "the part must reach its ancestor's file through the origin map"
        );
    }

    #[test]
    fn a_layer_without_any_lineage_file_stays_empty() {
        let generated = named_layer("Generated");
        let old_scene = scene_with_layers([]);
        let new_scene = scene_with_layers([generated]);

        assert_eq!(
            reconcile_scene_paths(&old_scene, &[], &new_scene),
            vec![PathBuf::new()],
            "a layer without a source file must not borrow another layer's file"
        );
    }
}
