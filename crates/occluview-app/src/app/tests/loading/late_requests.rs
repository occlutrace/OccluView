use super::*;

#[test]
fn superseded_replace_drops_its_result_and_keeps_other_scene_work_queued() {
    let mut app = test_app("replace-superseded");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let active = delivered_load_for_scene(
        target.scene_key,
        target.document.content_revision,
        named_scene("scene-b", 10.0),
        SceneLoadMode::Replace,
        "/cases/b.stl",
    );
    let other_key = workspace::id::SceneKey::from_raw_for_test(2, 2).expect("other target key");
    target.loader.install_active(active);
    target.loader.enqueue(SceneLoadRequest {
        scene_key: other_key,
        paths: vec![PathBuf::from("/cases/other-scene.stl")],
        source: "open",
        mode: SceneLoadMode::Append,
        content_revision_at_request: 0,
        dirty_at_request: false,
        requested_at: Instant::now(),
    });
    target.loader.enqueue(SceneLoadRequest {
        scene_key: target.scene_key,
        paths: vec![PathBuf::from("/cases/newer.stl")],
        source: "open",
        mode: SceneLoadMode::Replace,
        content_revision_at_request: target.document.content_revision,
        dirty_at_request: false,
        requested_at: Instant::now(),
    });
    assert!(
        target
            .loader
            .active_load_for_test()
            .expect("active load")
            .superseded
    );
    assert_eq!(target.loader.queued_len(), 2);

    target.poll_scene_load(&egui::Context::default());

    assert_eq!(
        scene_names_for_context(&target),
        vec!["scene-a".to_string()],
        "the superseded Replace result cannot commit"
    );
    assert!(target.ui.pending_replace_open.is_none());
    assert!(target.loader.active_load_for_test().is_none());
    assert_eq!(
        target
            .loader
            .queued_for_test()
            .iter()
            .map(|request| (request.scene_key, request.paths[0].clone()))
            .collect::<Vec<_>>(),
        vec![
            (other_key, PathBuf::from("/cases/other-scene.stl")),
            (target.scene_key, PathBuf::from("/cases/newer.stl")),
        ],
        "the other scene's earlier work keeps its place ahead of the newer Replace"
    );
}

#[test]
fn parked_replace_keeps_the_request_it_was_authorized_for() {
    let mut app = test_app("parked-request");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let pending = delivered_load_for_scene(
        target.scene_key,
        target.document.content_revision,
        named_scene("scene-b", 10.0),
        SceneLoadMode::Replace,
        "/cases/b.stl",
    );
    let expected_paths = pending.paths.clone();
    let expected_requested_at = pending.requested_at;
    target
        .document
        .edit_mode
        .begin_layer_edit(
            &target.document.scene.as_ref().expect("scene").meshes()[0],
            EditModeCommand::MoveLayer,
        )
        .expect("layer edit session");
    apply_result(&mut target, pending, Ok(named_scene("scene-b", 10.0)));

    let parked = target
        .ui
        .pending_replace_open
        .as_ref()
        .expect("parked open");
    assert_eq!(parked.paths, expected_paths);
    assert_eq!(parked.source, "open");
    assert_eq!(parked.requested_at, expected_requested_at);
}

#[test]
fn parked_replace_failure_is_reported_instead_of_parked_behind_the_guard() {
    let mut app = test_app("parked-replace-failure");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let revision_at_request = target.document.content_revision;
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    target.document.mark_mesh_edits_unsaved(layer_id);
    let (_sender, receiver) = std::sync::mpsc::channel();
    let pending = PendingSceneLoad {
        scene_key: target.scene_key,
        paths: vec![PathBuf::from("/cases/b.stl")],
        source: "open",
        mode: SceneLoadMode::Replace,
        started_at: Instant::now(),
        receiver,
        superseded: false,
        content_revision_at_request: revision_at_request,
        dirty_at_request: false,
        requested_at: Instant::now(),
    };
    target
        .loader
        .park_decoded(crate::scene_loading::DecodedSceneLoad {
            pending,
            result: Err(anyhow::anyhow!("unreadable")),
        });

    target.poll_scene_load(&egui::Context::default());

    assert!(
        target.ui.app_error.is_some(),
        "a failed parked Replace must report its failure"
    );
    assert!(
        target.ui.pending_replace_open.is_none(),
        "a failed load discards nothing and needs no guard"
    );
    assert!(
        target.document.has_unsaved_mesh_edits(),
        "the parked failure must leave the live scene and its edits alone"
    );
    assert_eq!(
        scene_names_for_context(&target),
        vec!["scene-a".to_string()]
    );
}

#[test]
fn late_replace_arriving_mid_align_drag_does_not_discard_the_pose() {
    let mut app = test_app("replace-mid-align-drag");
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

    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start: Affine3A::IDENTITY,
        grab_local: glam::Vec3::ZERO,
    });
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(glam::Vec3::new(3.0, 0.0, 0.0)),
    );

    assert!(
        target.document.has_unsaved_mesh_edits(),
        "a pose the operator can see on screen is work, from the first frame"
    );

    apply_result(&mut target, pending, Ok(named_scene("scene-b", 10.0)));

    assert_eq!(
        scene_names_for_context(&target),
        vec!["scene-a".to_string()],
        "a move in progress must not be discarded by an older open"
    );
    assert!(
        target.ui.pending_replace_open.is_some(),
        "the operator answers the guard"
    );
    let pose = target.document.scene.as_ref().expect("scene").meshes()[0].transform;
    assert_eq!(
        pose,
        Affine3A::from_translation(glam::Vec3::new(3.0, 0.0, 0.0))
    );
}

#[test]
fn removing_the_last_layer_does_not_edit_the_scene_while_a_handle_is_alive() {
    let mut app = test_app("remove-last-layer");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    target.document.current_paths = vec![PathBuf::from("/cases/a.stl")];
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();

    let scene_snapshot = target.document.scene.as_ref().expect("scene").clone();
    let paths_snapshot = target.document.current_paths.clone();
    target.apply_layer_overlay_changes(
        scene_snapshot,
        &paths_snapshot,
        LayerOverlayChanges {
            context_request: Some(LayerContextRequest {
                index: 0,
                layer_id,
                action: LayerContextAction::Remove,
            }),
            layer_edits: Vec::new(),
            ..LayerOverlayChanges::default()
        },
        &egui::Context::default(),
    );

    assert!(target.document.scene.is_none(), "the last layer is gone");
    assert!(target.document.current_paths.is_empty());
    assert!(target.document.unsaved_edit_layer_ids.is_empty());
}

#[test]
fn a_scene_replace_clears_an_open_drags_provisional_pose() {
    let mut app = test_app("replace-clears-drag-pose");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let start = target.document.scene.as_ref().expect("scene").meshes()[0].transform;
    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: glam::Vec3::ZERO,
    });
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(glam::Vec3::new(2.0, 0.0, 0.0)),
    );
    assert!(
        target.document.has_unsaved_mesh_edits(),
        "fixture: the open drag is holding a moved pose"
    );

    let mut pending = delivered_load_for_scene(
        target.scene_key,
        target.document.content_revision,
        named_scene("scene-b", 10.0),
        SceneLoadMode::Replace,
        "/cases/b.stl",
    );
    pending.dirty_at_request = true;
    pending.content_revision_at_request = target.document.content_revision;
    apply_result(&mut target, pending, Ok(named_scene("scene-b", 10.0)));

    assert_eq!(
        scene_names_for_context(&target),
        vec!["scene-b".to_string()],
        "fixture: the confirmed replace was applied"
    );
    assert!(
        !target.document.has_unsaved_mesh_edits(),
        "the replaced scene holds no work from the old one, drag pose included"
    );
}

#[test]
fn clearing_the_scene_clears_an_open_drags_provisional_pose() {
    let mut app = test_app("clear-clears-drag-pose");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let start = target.document.scene.as_ref().expect("scene").meshes()[0].transform;
    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: glam::Vec3::ZERO,
    });
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(glam::Vec3::new(2.0, 0.0, 0.0)),
    );

    target.clear_scene();

    assert!(
        target.document.scene.is_none(),
        "fixture: the scene is gone"
    );
    assert!(
        !target.document.has_unsaved_mesh_edits(),
        "a cleared scene has nothing unsaved, drag pose included"
    );
}

#[test]
fn the_guard_save_flow_does_not_report_nothing_to_save_about_a_held_drag() {
    let mut app = test_app("guard-save-mid-drag");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let start = target.document.scene.as_ref().expect("scene").meshes()[0].transform;
    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: glam::Vec3::ZERO,
    });
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(glam::Vec3::new(2.0, 0.0, 0.0)),
    );
    assert!(
        target.document.has_unsaved_mesh_edits(),
        "fixture: work is held"
    );

    let listed = target.pending_layer_exports();

    let pending = match listed {
        PendingLayerExports::Ready { pending, .. } => pending,
        PendingLayerExports::Nothing => panic!(
            "a held drag is work: the flow must build the work list, not answer \
             that there is nothing to save"
        ),
        PendingLayerExports::StrokeInFlight => panic!(
            "no Sculpt stroke is live here, so the flow must not report one as \
             still landing"
        ),
    };
    assert_eq!(
        pending.iter().map(|(_, id)| *id).collect::<Vec<_>>(),
        vec![layer_id],
        "and the work list must name the layer the operator moved"
    );
    assert!(
        target.document.edit_mode.undo_layer_id() == Some(layer_id),
        "with the gesture released into the one recorded step"
    );
}

#[test]
fn an_append_does_not_discard_a_held_drag_pose_it_carries_forward() {
    let mut app = test_app("append-carries-held-pose");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    target.document.current_paths = vec![PathBuf::from("/cases/a.stl")];
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let start = target.document.scene.as_ref().expect("scene").meshes()[0].transform;
    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: glam::Vec3::ZERO,
    });
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(glam::Vec3::new(3.0, 0.0, 0.0)),
    );
    let moved = target.document.scene.as_ref().expect("scene").meshes()[0].transform;

    let pending = delivered_load_for_scene(
        target.scene_key,
        target.document.content_revision,
        named_scene("scene-b", 20.0),
        SceneLoadMode::Append,
        "/cases/b.stl",
    );
    apply_result(&mut target, pending, Ok(named_scene("scene-b", 20.0)));

    let scene = target.document.scene.as_ref().expect("scene");
    assert_eq!(scene.meshes().len(), 2, "fixture: the append landed");
    assert_eq!(
        scene.meshes()[0].transform,
        moved,
        "fixture: the append kept the moved pose"
    );
    assert!(
        target.document.has_unsaved_mesh_edits(),
        "a pose that survived into the new scene is still unsaved work"
    );
    assert!(
        target.document.unsaved_edit_layer_ids.contains(&layer_id),
        "and it must be a committed edit, or the close guard cannot name it"
    );
    assert!(
        target.document.edit_mode.undo_layer_id() == Some(layer_id),
        "with the one history step the release would have recorded"
    );
}

#[test]
fn a_parked_request_supersedes_replaces_already_in_the_queue() {
    let mut app = test_app("parked-supersedes-queued");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    target.loader.enqueue(SceneLoadRequest {
        scene_key: target.scene_key,
        paths: vec![PathBuf::from("/cases/older.stl")],
        source: "open",
        mode: SceneLoadMode::Replace,
        content_revision_at_request: target.document.content_revision,
        dirty_at_request: false,
        requested_at: Instant::now(),
    });
    target
        .document
        .edit_mode
        .begin_layer_edit(
            &target.document.scene.as_ref().expect("scene").meshes()[0],
            EditModeCommand::MoveLayer,
        )
        .expect("layer edit session");
    target.replace_paths(&[PathBuf::from("/cases/newer.stl")], "open");

    assert!(
        target.ui.pending_replace_open.is_some(),
        "the newest request is held for the guard"
    );
    assert!(
        !target.loader.has_queued_for(target.scene_key),
        "the older queued Replace is obsolete and must not survive to clobber \
         the scene the operator asked for last"
    );
}

/// A provisional drag pose is an unsaved mesh edit (`has_unsaved_mesh_edits`), so
/// starting it must advance `content_revision`; a Replace authorized before the drag
/// must then be parked for the guard instead of discarding the move on screen.
#[test]
fn late_align_drag_after_an_authorized_replace_is_guarded() {
    let mut app = test_app("replace-late-drag");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    // The operator confirmed discarding the scene's edits, so the Replace was
    // authorized while the document was dirty, at this content revision.
    let authorized_revision = target.document.content_revision;
    let mut pending = delivered_load_for_scene(
        target.scene_key,
        authorized_revision,
        named_scene("scene-b", 10.0),
        SceneLoadMode::Replace,
        "/cases/b.stl",
    );
    pending.dirty_at_request = true;

    // While the file is still loading, the operator starts moving a layer.
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let start = target.document.scene.as_ref().expect("scene").meshes()[0].transform;
    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: glam::Vec3::ZERO,
    });
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(glam::Vec3::new(3.0, 0.0, 0.0)),
    );
    assert!(
        target.document.has_unsaved_mesh_edits(),
        "fixture: the open drag is unsaved work"
    );

    apply_result(&mut target, pending, Ok(named_scene("scene-b", 10.0)));

    assert_eq!(
        scene_names_for_context(&target),
        vec!["scene-a".to_string()],
        "a move started after the Replace was authorized must not be discarded"
    );
    assert!(
        target.ui.pending_replace_open.is_some(),
        "the operator must answer the unsaved-work guard again"
    );
}
