//! Builds the post-split scene for an accepted Bridge Split preview: the source
//! layer becomes part A and part B is inserted directly after it.

use occluview_core::{Mesh, Scene, SceneMesh, SceneMeshId};
use occluview_mesh_edit::CoreBridgeSplitResult;
use std::sync::Arc;

use super::BridgeSplitTarget;

/// Why an accepted preview cannot be applied to the scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BridgeSplitSceneApplyError {
    TargetUnavailable,
    TargetChanged,
    InvalidPreview,
}

/// The split scene, the id of the layer that became part A, and the id of the
/// inserted part B layer.
pub(crate) struct BridgeSplitSceneResult {
    pub(crate) scene: Scene,
    pub(crate) source_layer_id: SceneMeshId,
    pub(crate) part_b_layer_id: SceneMeshId,
}

/// Build the scene for an accepted preview without mutating `scene`.
///
/// The target layer keeps its id and presentation and receives `part_a`;
/// `part_b` is inserted directly after it with the same presentation and the
/// source's import provenance. Fails with `InvalidPreview` when a part has no
/// triangles, `TargetUnavailable` when the target is missing, hidden or a point
/// cloud, and `TargetChanged` when the layer no longer matches `target`.
pub(crate) fn apply_preview_to_scene(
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

    draft.meshes_mut()[index].mesh = Arc::new(preview.part_a.clone());
    let source_layer_id = source.id();
    let part_b = part_b_layer(&source, preview.part_b.clone());
    let part_b_layer_id = part_b.id();
    draft.insert(index + 1, part_b);

    Ok(BridgeSplitSceneResult {
        scene: draft,
        source_layer_id,
        part_b_layer_id,
    })
}

/// Part B under a new id with the source layer's presentation and import provenance.
fn part_b_layer(source: &SceneMesh, mesh: Mesh) -> SceneMesh {
    let mut layer = SceneMesh::new(mesh)
        .with_source_layer_id(source.export_source_layer_id())
        .with_import_provenance(source)
        .with_transform(source.transform)
        .with_tint(source.tint)
        .with_opacity(source.opacity)
        .with_wireframe(source.wireframe)
        .with_show_vertex_colors(source.show_vertex_colors)
        .with_show_texture(source.show_texture);
    layer.visible = source.visible;
    layer.show_orientation = source.show_orientation;
    layer
}
