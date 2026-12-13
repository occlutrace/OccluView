#![allow(clippy::expect_used, clippy::float_cmp, clippy::unwrap_used)]

use super::*;
use super::authority_tests::app_with_a_landed_fit;
use crate::edit_mode::EditModeCommand;
use glam::Vec3;
use std::sync::Arc;

/// A pose equal to the current one is accepted without a history step, so a
/// repeated fit adds nothing to Undo.
#[test]
fn a_pose_equal_to_the_current_one_records_nothing() {
    let (mut app, moving_id, _fixed_id) = app_with_a_landed_fit("align-noop-pose");
    let mut scene = app.active_context().expect("live test scene");
    let current = scene
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()
        .iter()
        .find(|entry| entry.id() == moving_id)
        .expect("moving layer")
        .transform;

    assert!(
        scene.commit_align_affine(current),
        "a pose that changes nothing is still an accepted fit"
    );
    assert_eq!(
        scene.document.edit_mode.undo_len(),
        0,
        "an unchanged pose must not become an undo step"
    );
    assert!(
        !scene.document.unsaved_edit_layer_ids.contains(&moving_id),
        "a pose that did not change is not unsaved work"
    );

    assert!(
        scene.commit_align_affine(current),
        "a repeated no-op command is still accepted"
    );
    assert_eq!(
        scene.document.edit_mode.undo_len(),
        0,
        "repeating the no-op must not grow the undo stack either"
    );
}

#[test]
fn exported_align_pose_keeps_undo_without_an_unsaved_guard() {
    let (mut app, moving_id, _fixed_id) = app_with_a_landed_fit("align-export-guard");
    let mut scene = app.active_context().expect("live test scene");
    assert!(scene.commit_align_affine(glam::Affine3A::from_translation(Vec3::Y)));
    assert!(!scene.document.edit_mode.has_active_session());
    assert!(scene.document.edit_mode.is_dirty());
    assert!(scene.document.close_needs_guard());
    assert!(scene.document.replacement_needs_guard());

    // This is the document transition made only after a successful export.
    scene.document.forget_unsaved_edits(&[moving_id]);
    assert_eq!(scene.document.edit_mode.undo_len(), 1);
    assert!(!scene.document.close_needs_guard());
    assert!(!scene.document.replacement_needs_guard());

    scene.document.unsaved_drag_pose = true;
    assert!(scene.document.close_needs_guard());
    assert!(scene.document.replacement_needs_guard());
}

/// A job can outlive the layer it was computed from. The boundary has to refuse
/// the pose instead of installing a scene that has lost the layer, and the
/// caller has to see the refusal.
#[test]
fn a_pose_is_refused_when_the_moving_layer_is_gone() {
    let (mut app, moving_id, _fixed_id) = app_with_a_landed_fit("align-vanished-layer");
    let without_moving = {
        let current = app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene");
        let mut next = current.as_ref().clone();
        let index = next
            .meshes()
            .iter()
            .position(|entry| entry.id() == moving_id)
            .expect("moving layer");
        next.remove(index);
        next
    };
    app.workspace.scenes[0].document.scene = Some(Arc::new(without_moving));

    let mut scene = app.active_context().expect("live test scene");
    assert!(
        !scene.commit_align_affine(glam::Affine3A::from_translation(Vec3::Y)),
        "a layer that left the scene cannot be posed"
    );
    assert_eq!(
        scene.document.edit_mode.undo_len(),
        0,
        "a refused pose must not record history"
    );
    assert_eq!(
        scene
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()
            .len(),
        1,
        "the surviving scene is untouched"
    );
}

/// Another edit holding the transaction makes the pose boundary refuse and
/// leave the scene untouched.
#[test]
fn a_pose_is_refused_while_another_edit_owns_the_transaction() {
    let (mut app, moving_id, _fixed_id) = app_with_a_landed_fit("align-busy-transaction");
    let mut scene = app.active_context().expect("live test scene");
    let current = scene.document.scene.clone().expect("scene");
    let token = scene
        .document
        .edit_mode
        .begin_scene_edit(&current, moving_id, EditModeCommand::MoveLayer)
        .expect("another edit owns the scene");
    drop(current);
    let pose = glam::Affine3A::from_translation(Vec3::Y);

    assert!(
        !scene.commit_align_affine(pose),
        "the transaction owner must be respected"
    );
    assert_eq!(
        scene.document.edit_mode.undo_len(),
        0,
        "a refused pose must not record history"
    );
    assert!(
        !scene.document.unsaved_edit_layer_ids.contains(&moving_id),
        "a refused pose is not unsaved work"
    );
    let transform = scene
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()
        .iter()
        .find(|entry| entry.id() == moving_id)
        .expect("moving layer")
        .transform;
    assert_ne!(transform, pose, "the refused pose never reached the scene");

    scene
        .document
        .edit_mode
        .finish_layer_edit_error(token, "Canceled".into());
}

/// Resetting the Align state for a scene clear revokes the generation a job was
/// submitted under, so a completion already queued for it is discarded before
/// the UI polls. It exercises the reset, not the full document close path.
#[test]
fn resetting_the_align_state_discards_a_queued_completion() {
    let (mut app, _moving_id, _fixed_id) = app_with_a_landed_fit("align-reset-generation");
    let mut scene = app.active_context().expect("live test scene");
    scene.tools.align.pending_fit = scene.current_fit_key();
    let stale_generation = scene.align_worker_mut().generation();
    let worker = scene.align_worker_mut();
    worker.publish_for_tests(
        stale_generation,
        AlignOutcome::Candidates(fit_tests::candidate_result(Rigid::new(
            glam::DQuat::IDENTITY,
            glam::DVec3::X,
        ))),
    );

    // The Align state resets before the queued completion is polled.
    scene.reset_align_state_for_scene_clear();
    assert_ne!(
        scene.align_worker_mut().generation(),
        stale_generation,
        "the reset must revoke the generation the completion was stamped with"
    );
    assert!(
        scene.align_worker_mut().drain().is_empty(),
        "a completion queued before the reset is discarded"
    );
    scene.drain_align_worker(&egui::Context::default());
    assert_eq!(
        scene.document.edit_mode.undo_len(),
        0,
        "the discarded completion must not become a history step"
    );
}
