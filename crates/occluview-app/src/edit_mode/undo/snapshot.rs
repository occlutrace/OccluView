use std::mem::{size_of, size_of_val};

use occluview_core::{Mesh, Scene, SceneMesh, SceneMeshId};

use crate::app::workspace::history::{HistoryPayload, MemoryContribution};

/// Pre-operation payload for one undo step: a single layer or a whole scene.
#[derive(Clone, Debug)]
pub(crate) enum MeshEditUndoSnapshot {
    Layer(SceneMesh),
    Scene {
        scene: Scene,
        /// Exact layer-id set the live scene must hold to restore this snapshot:
        /// a layer added since would be deleted, one removed since resurrected.
        /// Stamped to the post-op id-set, or to the restored scene's id-set for
        /// the reverse step.
        guard_ids: Vec<SceneMeshId>,
    },
}

impl HistoryPayload for MeshEditUndoSnapshot {
    fn memory_contribution(&self, _declared_bytes: usize) -> MemoryContribution {
        match self {
            Self::Layer(layer) => MemoryContribution::layer(layer),
            Self::Scene { scene, guard_ids } => {
                MemoryContribution::scene(scene, guard_ids.capacity())
            }
        }
    }
}

/// Layer ids in scene order. Ids are unique, so the list is a faithful set
/// fingerprint.
pub(super) fn scene_layer_ids(scene: &Scene) -> Vec<SceneMeshId> {
    scene.meshes().iter().map(SceneMesh::id).collect()
}

/// Whether the live scene holds exactly the guarded id-set, in any order. Ids
/// are unique, so equal length plus containment means no layer was added or
/// removed since the snapshot.
pub(super) fn scene_matches_guard(scene: &Scene, guard_ids: &[SceneMeshId]) -> bool {
    scene.meshes().len() == guard_ids.len()
        && scene
            .meshes()
            .iter()
            .all(|entry| guard_ids.contains(&entry.id()))
}

pub(super) fn layer_snapshot_bytes(layer: &SceneMesh) -> usize {
    scene_mesh_snapshot_bytes_from_mesh(&layer.mesh)
}

pub(super) fn scene_mesh_snapshot_bytes_from_mesh(mesh: &Mesh) -> usize {
    let texture_bytes = mesh.texture().map_or(0, |texture| texture.rgba.len());
    size_of::<SceneMesh>()
        .saturating_add(size_of_val(mesh.vertices()))
        .saturating_add(size_of_val(mesh.indices()))
        .saturating_add(texture_bytes)
}

pub(super) fn scene_snapshot_bytes(scene: &Scene) -> usize {
    scene
        .meshes()
        .iter()
        .fold(size_of::<Scene>(), |bytes, layer| {
            bytes.saturating_add(layer_snapshot_bytes(layer))
        })
}

/// Bytes charged for the Cancel baseline: scene and layer metadata only, meshes
/// are shared.
pub(in crate::edit_mode) fn checkpoint_bytes(scene: &Scene) -> usize {
    size_of::<Scene>() + scene.meshes().len().saturating_mul(size_of::<SceneMesh>())
}
