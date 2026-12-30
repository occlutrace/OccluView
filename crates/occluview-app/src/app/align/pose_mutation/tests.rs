//! Align pose mutation tests: no-op poses, undoable pose edits, and scene snapshots.

use std::sync::Arc;

use occluview_core::test_support::acquire_render_test_guard;

use glam::{Affine3A, Vec3};

use crate::app::SceneContext;
use crate::app::test_support::live_viewport_on_gpu;
use crate::edit_mode::EditModeCommand;
use crate::live_viewport::SharedLiveViewport;

use super::super::test_support::{app_with_a_landed_fit, app_with_a_pair};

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
    assert!(scene.commit_align_affine(Affine3A::from_translation(Vec3::Y)));
    assert!(!scene.document.edit_mode.has_active_session());
    assert!(scene.document.edit_mode.is_dirty());
    assert!(scene.document.close_needs_guard());
    assert!(scene.document.replacement_needs_guard());

    scene.document.forget_unsaved_edits(&[moving_id]);
    assert_eq!(scene.document.edit_mode.undo_len(), 1);
    assert!(!scene.document.close_needs_guard());
    assert!(!scene.document.replacement_needs_guard());

    scene.document.unsaved_drag_pose = true;
    assert!(scene.document.close_needs_guard());
    assert!(scene.document.replacement_needs_guard());
}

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
        !scene.commit_align_affine(Affine3A::from_translation(Vec3::Y)),
        "a layer that left the scene cannot be posed"
    );
    assert_eq!(
        scene.document.edit_mode.undo_len(),
        0,
        "a refused pose must not record history"
    );
    assert_eq!(
        scene.document.scene.as_ref().expect("scene").meshes().len(),
        1,
        "the surviving scene is untouched"
    );
}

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
    let pose = Affine3A::from_translation(Vec3::Y);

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
        .finish_edit_error(token, "Canceled".into());
}

#[test]
fn a_matching_pose_is_refused_while_another_edit_owns_the_transaction() {
    let (mut app, moving_id, _fixed_id) = app_with_a_landed_fit("align-busy-noop");
    let mut scene = app.active_context().expect("live test scene");
    let current_pose = scene
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()
        .iter()
        .find(|entry| entry.id() == moving_id)
        .expect("moving layer")
        .transform;
    let current = scene.document.scene.clone().expect("scene");
    let token = scene
        .document
        .edit_mode
        .begin_scene_edit(&current, moving_id, EditModeCommand::MoveLayer)
        .expect("another edit owns the scene");
    drop(current);

    assert!(
        !scene.commit_align_affine(current_pose),
        "another edit's transaction must refuse a matching pose too"
    );
    assert_eq!(
        scene.document.edit_mode.undo_len(),
        0,
        "a refused pose must not record history"
    );

    scene
        .document
        .edit_mode
        .finish_edit_error(token, "Canceled".into());
}

/// Syncs the GPU scene as a frame does; true when the layers were uploaded again.
fn uploads_again(context: &SceneContext<'_>, viewport: &SharedLiveViewport) -> bool {
    let scene = context.document.scene.clone().expect("live scene");
    let sources = context.prepared_scene_sources(&scene);
    let updates = context.prepared_scene_updates(&scene);
    viewport
        .lock()
        .expect("viewport lock")
        .sync_scene(&sources, &updates)
}

#[test]
fn a_committed_pose_moves_a_layer_without_uploading_the_scene_again() {
    let _gpu = acquire_render_test_guard("render");
    let Some((_state, viewport)) = live_viewport_on_gpu("pose-keeps-gpu-buffers") else {
        return;
    };
    let (mut app, ..) = app_with_a_pair("pose-keeps-gpu-buffers");
    app.workspace.scenes[0].render.live_viewport = Some(Arc::clone(&viewport));
    let mut context = app.active_context().expect("live test scene");
    assert!(
        uploads_again(&context, &viewport),
        "the first frame uploads"
    );

    assert!(context.commit_align_affine(Affine3A::from_translation(Vec3::Y)));

    assert!(
        !uploads_again(&context, &viewport),
        "a pose is a new matrix for the same buffers"
    );
}
