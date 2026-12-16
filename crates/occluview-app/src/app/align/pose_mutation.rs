//! Staging one undoable layer-pose change against a scene clone; installing it stays
//! with the caller.

use glam::Affine3A;

use occluview_core::{Scene, SceneMeshId};

use crate::edit_mode::{BusyFinish, EditModeCommand, EditModeController};

/// Outcome of staging one layer-pose change.
pub(super) enum PoseMutation {
    /// The layer is absent or another edit owns the controller.
    Refused,
    /// The layer already has the requested pose.
    Unchanged,
    /// The scene with the new pose, already recorded as one history step.
    Changed(Scene),
}

/// Stage `pose` for `moving` as one history step, leaving `scene` untouched.
/// `Refused` when the layer is absent or the controller is busy; `Unchanged` when the pose matches.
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
    let finish = history.finish_scene_edit_success(token, &next);
    if finish != BusyFinish::Applied {
        tracing::warn!(?finish, "layer pose edit finish did not apply");
    }
    PoseMutation::Changed(next)
}

#[cfg(test)]
mod pose_tests;
