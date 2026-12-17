//! Builds the post-split scene for an accepted Bridge Split preview.

use occluview_core::{Scene, SceneMeshId};
use occluview_mesh_edit::CoreBridgeSplitResult;

use super::BridgeSplitTarget;
use crate::layer_actions::clone_layer_with_mesh;

/// Why an accepted preview cannot be applied to the scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BridgeSplitSceneApplyError {
    /// The target layer is missing, hidden, or a point cloud.
    TargetUnavailable,
    /// The live target layer no longer matches the captured target.
    TargetChanged,
    /// One of the preview's split parts has no triangles.
    InvalidPreview,
}

/// The split scene, the id of the layer that became part A, and the id of the inserted
/// part B layer.
pub struct BridgeSplitSceneResult {
    /// Scene with part A replacing the target layer and part B inserted after it.
    pub scene: Scene,
    /// Id of the target layer, which now holds part A.
    pub source_layer_id: SceneMeshId,
    /// Id of the newly inserted part B layer.
    pub part_b_layer_id: SceneMeshId,
}

/// Build the scene for an accepted preview without mutating `scene`, inserting part B after the
/// target layer.
///
/// # Errors
///
/// Returns [`BridgeSplitSceneApplyError::InvalidPreview`] when either split part is
/// empty, [`BridgeSplitSceneApplyError::TargetUnavailable`] when the target layer is
/// missing, hidden or a point cloud, and [`BridgeSplitSceneApplyError::TargetChanged`]
/// when the live target no longer matches `target`.
pub fn apply_preview_to_scene(
    scene: &Scene,
    target: BridgeSplitTarget,
    preview: &CoreBridgeSplitResult,
) -> Result<BridgeSplitSceneResult, BridgeSplitSceneApplyError> {
    if preview.part_a.triangle_count() == 0 || preview.part_b.triangle_count() == 0 {
        return Err(BridgeSplitSceneApplyError::InvalidPreview);
    }

    let mut draft = scene.clone();
    let Some(index) = draft
        .meshes()
        .iter()
        .position(|entry| entry.id() == target.layer_id)
    else {
        return Err(BridgeSplitSceneApplyError::TargetUnavailable);
    };
    let source = draft.meshes()[index].clone();
    if !source.visible || source.mesh.is_point_cloud() {
        return Err(BridgeSplitSceneApplyError::TargetUnavailable);
    }
    if BridgeSplitTarget::capture(&source) != target {
        return Err(BridgeSplitSceneApplyError::TargetChanged);
    }

    draft.meshes_mut()[index] = source.with_mesh(preview.part_a.clone());
    let source_layer_id = source.id();
    let part_b = clone_layer_with_mesh(&source, preview.part_b.clone());
    let part_b_layer_id = part_b.id();
    draft.insert(index + 1, part_b);

    Ok(BridgeSplitSceneResult {
        scene: draft,
        source_layer_id,
        part_b_layer_id,
    })
}
