//! Staging one undoable layer-pose change against a scene clone. Installing the
//! staged scene, its render state, and its tool claims stays with the caller.

use glam::Affine3A;

use occluview_core::{Scene, SceneMeshId};

use crate::edit_mode::{EditModeCommand, EditModeController};

/// Outcome of staging one layer-pose change.
pub(super) enum PoseMutation {
    /// The layer is not in the scene, or the edit controller refused the step.
    Refused,
    /// The layer already has the requested pose.
    Unchanged,
    /// The scene with the new pose, already recorded as one history step.
    Changed(Scene),
}

/// Stage `pose` for `moving` as one history step, leaving `scene` untouched.
///
/// Poses compare with `Affine3A` equality. `Refused` when the layer is absent or
/// another edit owns the controller, `Unchanged` when the pose already matches.
pub(super) fn stage_layer_pose(
    scene: &Scene,
    history: &mut EditModeController,
    moving: SceneMeshId,
    pose: Affine3A,
) -> PoseMutation {
    let Some(index) = scene.meshes().iter().position(|layer| layer.id() == moving) else {
        return PoseMutation::Refused;
    };
    if history.is_busy() {
        return PoseMutation::Refused;
    }
    if scene.meshes()[index].transform == pose {
        return PoseMutation::Unchanged;
    }
    let mut next = scene.clone();
    let Some(token) = history.begin_scene_edit(&next, moving, EditModeCommand::MoveLayer) else {
        return PoseMutation::Refused;
    };
    next.meshes_mut()[index].transform = pose;
    let _ = history.finish_scene_edit_success(token, &next);
    PoseMutation::Changed(next)
}

#[cfg(test)]
#[path = "pose_tests.rs"]
mod pose_tests;
