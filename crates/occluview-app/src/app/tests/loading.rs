//! Scene loading tests: guarded replace, queued appends, and parked work across scenes.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "Loading tests assert fixture setup and expected outcomes."
)]

use std::path::PathBuf;

use anyhow::Result;
use glam::Affine3A;
use occluview_core::Scene;

use super::app_test_support::{
    delivered_load_for, named_scene, push_named_layer, scene_names_for_context, test_app,
};
use super::layer_export::PendingLayerExports;
use super::layers_overlay::LayerOverlayChanges;
use super::workspace::commands::SplitSide;
use super::*;
use crate::align::state::AlignDrag;
use crate::edit_mode::{BusyFinish, EditModeCommand};
use crate::scene_loading::{PendingSceneLoad, SceneLoadRequest};

fn delivered_load_for_scene(
    scene_key: workspace::id::SceneKey,
    content_revision_at_request: u64,
    scene: Scene,
    mode: SceneLoadMode,
    path: &str,
) -> PendingSceneLoad {
    delivered_load_for(scene_key, content_revision_at_request, scene, mode, path)
}

fn apply_result(context: &mut SceneContext<'_>, pending: PendingSceneLoad, result: Result<Scene>) {
    context.apply_scene_load_result(pending, result, &egui::Context::default());
}

#[test]
fn late_replace_arriving_during_a_busy_edit_is_parked_not_applied() {
    let mut app = test_app("late-replace-busy");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let pending = delivered_load_for_scene(
        target.scene_key,
        target.document.content_revision,
        named_scene("scene-b", 10.0),
        SceneLoadMode::Replace,
        "/cases/b.stl",
    );
    target
        .document
        .edit_mode
        .begin_layer_edit(
            &target.document.scene.as_ref().expect("scene").meshes()[0],
            EditModeCommand::MoveLayer,
        )
        .expect("layer edit session");
    assert!(target.document.edit_mode.is_busy());
    assert!(!target.document.has_unsaved_mesh_edits());

    apply_result(&mut target, pending, Ok(named_scene("scene-b", 10.0)));

    assert_eq!(
        scene_names_for_context(&target),
        vec!["scene-a".to_string()],
        "a live edit must not be replaced"
    );
    assert!(
        target.ui.pending_replace_open.is_some(),
        "the parked open is how the operator answers the guard"
    );
    assert!(target.document.edit_mode.is_busy());
}

#[test]
fn late_replace_after_a_committed_edit_is_parked() {
    let mut app = test_app("late-replace-committed");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let pending = delivered_load_for_scene(
        target.scene_key,
        target.document.content_revision,
        named_scene("scene-b", 10.0),
        SceneLoadMode::Replace,
        "/cases/b.stl",
    );

    let scene = target.document.scene.as_ref().expect("scene").clone();
    let token = target
        .document
        .edit_mode
        .begin_scene_edit(scene.as_ref(), layer_id, EditModeCommand::MoveLayer)
        .expect("scene edit session");
    assert_eq!(
        target
            .document
            .edit_mode
            .finish_scene_edit_success(token, scene.as_ref()),
        BusyFinish::Applied
    );
    target.document.mark_mesh_edits_unsaved(layer_id);
    assert!(target.document.has_unsaved_mesh_edits());

    apply_result(&mut target, pending, Ok(named_scene("scene-b", 10.0)));

    assert_eq!(
        scene_names_for_context(&target),
        vec!["scene-a".to_string()]
    );
    assert!(target.ui.pending_replace_open.is_some());
    assert!(target.document.has_unsaved_mesh_edits());
}

#[test]
fn replace_delivered_into_an_idle_clean_session_is_applied() {
    let mut app = test_app("replace-idle-clean");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let pending = delivered_load_for_scene(
        target.scene_key,
        target.document.content_revision,
        named_scene("scene-b", 10.0),
        SceneLoadMode::Replace,
        "/cases/b.stl",
    );
    let paths = pending.paths.clone();

    apply_result(&mut target, pending, Ok(named_scene("scene-b", 10.0)));

    assert!(
        target.ui.pending_replace_open.is_none(),
        "an idle clean session has nothing to guard"
    );
    assert!(target.loader.active_load_for_test().is_none());
    assert_eq!(
        scene_names_for_context(&target),
        vec!["scene-b".to_string()]
    );
    assert_eq!(target.document.current_paths, paths);
}

#[test]
fn replace_with_queued_append_frames_the_new_scene() {
    let mut app = test_app("replace-queued-append");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let pending = delivered_load_for_scene(
        target.scene_key,
        target.document.content_revision,
        named_scene("scene-b", 10.0),
        SceneLoadMode::Replace,
        "/cases/b.stl",
    );
    target.loader.enqueue(SceneLoadRequest {
        scene_key: target.scene_key,
        paths: vec![PathBuf::from("/cases/append.stl")],
        source: "test",
        mode: SceneLoadMode::Append,
        content_revision_at_request: target.document.content_revision,
        dirty_at_request: false,
        requested_at: pending.requested_at + Duration::from_millis(1),
    });
    assert!(target.loader.has_queued_for(target.scene_key));

    let loaded = named_scene("scene-b", 10.0);
    let expected_camera = home_camera_for_scene(&loaded);
    apply_result(&mut target, pending, Ok(loaded));

    assert_eq!(target.render.camera, Some(expected_camera));
}

#[test]
fn a_completed_load_stays_with_its_captured_scene_after_focus_changes() {
    let mut app = test_app("load-target-survives-focus-change");
    let first_key = app.workspace.scenes[0].key;
    {
        let mut first = app.scene_context(first_key).expect("first scene");
        first.queue_new_scene(SplitSide::Right);
    }
    app.apply_workspace_commands(&egui::Context::default());
    let second_key = app.workspace.scenes[1].key;
    app.scene_context(first_key)
        .expect("first scene")
        .set_scene(named_scene("first", 0.0), true);
    let mut second_scene = named_scene("second", 10.0);
    push_named_layer(&mut second_scene, "second-existing", 20.0);
    app.scene_context(second_key)
        .expect("second scene")
        .set_scene(second_scene, true);

    let pending = delivered_load_for_scene(
        second_key,
        app.scene_context(second_key)
            .expect("second scene")
            .document
            .content_revision,
        named_scene("imported", 30.0),
        SceneLoadMode::Append,
        "/cases/imported.stl",
    );
    app.loader.install_active(pending);
    let first_target = app.workspace.scenes[0].target();
    app.workspace.input.request_activation(first_target);

    app.scene_context(first_key)
        .expect("first scene")
        .poll_scene_load(&egui::Context::default());
    assert!(app.loader.active_for(second_key));
    assert_eq!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("first scene content")
            .meshes()
            .len(),
        1,
        "polling another pane cannot take the result"
    );

    app.scene_context(second_key)
        .expect("second scene")
        .poll_scene_load(&egui::Context::default());
    assert_eq!(
        app.workspace.scenes[1]
            .document
            .scene
            .as_ref()
            .expect("second scene content")
            .meshes()
            .len(),
        3,
        "the result commits to the captured scene even when another pane has focus"
    );
}

#[test]
fn blocked_append_in_one_scene_does_not_stall_another_scenes_load() {
    let mut app = test_app("blocked-append-other-scene-load");
    let first_key = app.workspace.scenes[0].key;
    {
        let mut first = app.scene_context(first_key).expect("first scene");
        first.set_scene(named_scene("first", 0.0), true);
        let scene = first
            .document
            .scene
            .as_ref()
            .expect("first content")
            .clone();
        assert!(
            first
                .document
                .edit_mode
                .begin_face_selection(&scene.meshes()[0], &scene,)
        );
        first.append_paths(&[PathBuf::from("/missing/first-append.stl")], "drop");
        assert!(first.loader.has_queued_for(first_key));
        assert!(first.loader.active_load_for_test().is_none());
    }

    {
        let mut first = app.scene_context(first_key).expect("first scene");
        first.queue_new_scene(SplitSide::Right);
    }
    app.apply_workspace_commands(&egui::Context::default());
    let second_key = app.workspace.scenes[1].key;

    {
        let mut second = app.scene_context(second_key).expect("second scene");
        second.replace_paths(&[PathBuf::from("/missing/second-open.stl")], "open");
    }

    assert!(
        app.loader.active_for(second_key),
        "the eligible second-scene request starts despite the hidden blocked Append"
    );
    assert!(app.loader.has_queued_for(first_key));
}

#[test]
fn successful_guarded_replace_rebinds_later_appends_without_reordering_other_scene_work() {
    let mut app = test_app("replace-rebinds-later-appends");
    let first_key = app.workspace.scenes[0].key;
    {
        let mut first = app.scene_context(first_key).expect("first scene");
        first.set_scene(named_scene("first", 0.0), true);
        let scene = first
            .document
            .scene
            .as_ref()
            .expect("first content")
            .clone();
        assert!(
            first
                .document
                .edit_mode
                .begin_face_selection(&scene.meshes()[0], &scene,)
        );
    }
    {
        let mut first = app.scene_context(first_key).expect("first scene");
        first.queue_new_scene(SplitSide::Right);
    }
    app.apply_workspace_commands(&egui::Context::default());
    let second_key = app.workspace.scenes[1].key;
    app.scene_context(first_key)
        .expect("first scene")
        .replace_paths(&[PathBuf::from("/cases/replacement.stl")], "open");
    assert!(app.ui.pending_replace_open.is_some());
    app.scene_context(second_key)
        .expect("second scene")
        .append_paths(&[PathBuf::from("/cases/second-after-open.stl")], "drop");
    app.scene_context(first_key)
        .expect("first scene")
        .append_paths(&[PathBuf::from("/cases/first-after-open.stl")], "drop");

    let mut first = app.scene_context(first_key).expect("first scene");
    let pending_open = first
        .ui
        .pending_replace_open
        .take()
        .expect("guarded Replace");
    // Confirming stands in for Discard before the two queued Appends.
    first.document.edit_mode.clear();
    first.replace_paths_confirmed(
        &pending_open.paths,
        pending_open.source,
        pending_open.requested_at,
    );
    let replace = first
        .loader
        .take_active_for_test(first_key)
        .expect("confirmed Replace starts before the later Appends");
    assert_eq!(replace.mode, SceneLoadMode::Replace);

    let mut delivered = delivered_load_for_scene(
        first_key,
        first.document.content_revision,
        named_scene("replacement", 10.0),
        SceneLoadMode::Replace,
        "/cases/replacement.stl",
    );
    delivered.requested_at = replace.requested_at;
    apply_result(&mut first, delivered, Ok(named_scene("replacement", 10.0)));
    let new_first_key = first.scene_key;
    assert_ne!(first_key, new_first_key, "Replace creates a new lifetime");
    drop(first);

    assert_eq!(
        app.loader
            .queued_for_test()
            .iter()
            .map(|request| (request.scene_key, request.paths[0].clone()))
            .collect::<Vec<_>>(),
        vec![
            (second_key, PathBuf::from("/cases/second-after-open.stl")),
            (new_first_key, PathBuf::from("/cases/first-after-open.stl")),
        ],
        "later Appends follow the new lifetime while global order is preserved"
    );
}

#[test]
fn failed_guarded_replace_keeps_later_appends_on_the_original_scene() {
    let mut app = test_app("failed-replace-keeps-appends");
    let first_key = app.workspace.scenes[0].key;
    let mut first = app.scene_context(first_key).expect("first scene");
    first.set_scene(named_scene("first", 0.0), true);
    let scene = first
        .document
        .scene
        .as_ref()
        .expect("first content")
        .clone();
    assert!(
        first
            .document
            .edit_mode
            .begin_face_selection(&scene.meshes()[0], &scene,)
    );
    first.replace_paths(&[PathBuf::from("/cases/replacement.stl")], "open");
    first.append_paths(&[PathBuf::from("/cases/after-open.stl")], "drop");

    let pending_open = first
        .ui
        .pending_replace_open
        .take()
        .expect("guarded Replace");
    first.document.edit_mode.clear();
    first.replace_paths_confirmed(
        &pending_open.paths,
        pending_open.source,
        pending_open.requested_at,
    );
    let replace = first
        .loader
        .take_active_for_test(first_key)
        .expect("confirmed Replace starts before the later Appends");
    let mut delivered = delivered_load_for_scene(
        first_key,
        first.document.content_revision,
        named_scene("replacement", 10.0),
        SceneLoadMode::Replace,
        "/cases/replacement.stl",
    );
    delivered.requested_at = replace.requested_at;
    apply_result(&mut first, delivered, Err(anyhow::anyhow!("unreadable")));

    assert_eq!(first.scene_key, first_key);
    assert_eq!(
        first
            .loader
            .queued_for_test()
            .iter()
            .map(|request| (request.scene_key, request.paths[0].clone()))
            .collect::<Vec<_>>(),
        vec![(first_key, PathBuf::from("/cases/after-open.stl"))],
        "a failed Replace leaves the queued Append eligible for the old scene"
    );
}

#[test]
fn append_remains_queued_while_an_edit_checkpoint_is_open() {
    let mut app = test_app("append-queued-during-edit");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let layer = target.document.scene.as_ref().expect("scene").meshes()[0].clone();
    let baseline = target.document.scene.as_ref().expect("scene").clone();
    assert!(
        target
            .document
            .edit_mode
            .begin_face_selection(&layer, &baseline)
    );

    target.append_paths(&[PathBuf::from("/cases/b.stl")], "test");

    assert!(target.loader.active_load_for_test().is_none());
    assert!(target.loader.decoded_load_for_test().is_none());
    assert!(target.loader.has_queued_for(target.scene_key));

    target.document.edit_mode.finish_edit_session();
    let request = target
        .loader
        .take_next_for(target.scene_key, &[])
        .expect("Append is eligible after Done closes the baseline");
    assert_eq!(request.scene_key, target.scene_key);
    assert_eq!(request.mode, SceneLoadMode::Append);
}

#[test]
fn decoded_append_waits_until_a_pending_mesh_edit_finishes() {
    let mut app = test_app("append-mid-edit");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    target.document.current_paths = vec![PathBuf::from("/cases/a.stl")];
    let token = target
        .document
        .edit_mode
        .begin_layer_edit(
            &target.document.scene.as_ref().expect("scene").meshes()[0],
            EditModeCommand::MoveLayer,
        )
        .expect("layer edit session");
    let pending = delivered_load_for_scene(
        target.scene_key,
        target.document.content_revision,
        named_scene("scene-b", 5.0),
        SceneLoadMode::Append,
        "/cases/b.stl",
    );
    target.loader.install_active(pending);

    target.poll_scene_load(&egui::Context::default());

    assert_eq!(
        target
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()
            .len(),
        1,
        "Append cannot replace the scene while a mesh edit is pending"
    );
    assert!(
        target.loader.decoded_for(target.scene_key),
        "the completed result stays parked and keeps the one global decoder slot"
    );

    assert_eq!(
        target.document.edit_mode.finish_layer_edit_success(token),
        BusyFinish::Applied
    );
    target.poll_scene_load(&egui::Context::default());

    assert_eq!(
        target
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()
            .len(),
        2,
        "the Append commits after pending mesh work finishes"
    );
    assert!(target.loader.decoded_load_for_test().is_none());
    assert!(target.ui.pending_replace_open.is_none());
    assert_eq!(target.document.current_paths.len(), 2);
}

#[test]
fn failed_append_leaves_camera_untouched() -> Result<()> {
    for navigated in [false, true] {
        let mut app = test_app("append-failure-camera");
        let mut target = app
            .active_context()
            .ok_or_else(|| anyhow::anyhow!("missing scene"))?;
        target.document.scene = Some(Arc::new(named_scene("loaded", 0.0)));
        target.reset_camera_to_home();
        let pending = delivered_load_for_scene(
            target.scene_key,
            target.document.content_revision,
            named_scene("unreadable", 10.0),
            SceneLoadMode::Append,
            "/cases/unreadable.stl",
        );
        target.loader.install_active(pending);
        let camera = target
            .render
            .camera
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("missing camera"))?;
        camera.focus_on(glam::Vec3::new(12.0, 4.0, 0.0));
        if navigated {
            target.request_camera_repaint(&egui::Context::default());
        }
        let before_failure = target.render.camera;
        let pending = target
            .loader
            .take_active_for_test(target.scene_key)
            .ok_or_else(|| anyhow::anyhow!("missing append"))?;

        apply_result(&mut target, pending, Err(anyhow::anyhow!("unreadable")));

        assert_eq!(
            target.render.camera, before_failure,
            "a failed append must leave the camera where the operator put it"
        );
        assert!(target.ui.app_error.is_some());
        assert_eq!(scene_names_for_context(&target), vec!["loaded"]);
    }
    Ok(())
}

#[test]
fn failed_replace_leaves_the_scene_and_its_edits_untouched() {
    let mut app = test_app("replace-failed");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    target.document.mark_mesh_edits_unsaved(layer_id);
    assert!(target.document.has_unsaved_mesh_edits());
    let pending = delivered_load_for_scene(
        target.scene_key,
        target.document.content_revision,
        named_scene("scene-b", 10.0),
        SceneLoadMode::Replace,
        "/cases/b.stl",
    );

    apply_result(&mut target, pending, Err(anyhow::anyhow!("unreadable")));

    assert!(
        target.document.has_unsaved_mesh_edits(),
        "a failed open must not clear the edits it never replaced"
    );
    assert!(target.document.unsaved_edit_layer_ids.contains(&layer_id));
    assert_eq!(
        scene_names_for_context(&target),
        vec!["scene-a".to_string()]
    );
    assert!(
        target.ui.app_error.is_some(),
        "the failure must be reported"
    );
    assert!(target.loader.active_load_for_test().is_none());
    assert!(target.ui.pending_replace_open.is_none());
}

#[path = "loading/late_requests.rs"]
mod late_requests;
