use super::*;

#[test]
fn undo_returns_an_uninitialized_destination_to_no_scene() {
    let (mut app, source, layer_id, _) = app_with_layer();
    let (destination, pane) = reserved_destination(&mut app);
    let destination_session = SceneSession::new(
        destination,
        pane,
        "Destination".to_owned(),
        None,
        &app.workspace.history,
    );
    app.workspace.scenes.push(destination_session);
    app.workspace.layout = WorkspaceLayout::SideBySide {
        left: app.workspace.scenes[0].pane,
        right: pane,
        ratio: 0.5,
    };

    app.transfer_layers(
        source,
        TransferDestination::Existing(destination),
        LayerIds::one(layer_id),
    )
    .unwrap();
    assert!(
        app.workspace.scenes[1].render.camera.is_some(),
        "the initialized destination gets a home camera"
    );
    assert!(
        app.workspace.scenes[1]
            .document
            .scene
            .as_ref()
            .unwrap()
            .meshes()
            .iter()
            .any(|layer| layer.id() == layer_id)
    );

    app.navigate_workspace_history(destination, HistoryDirection::Undo)
        .unwrap();
    assert!(app.workspace.scenes[1].document.scene.is_none());
    assert!(
        app.workspace.scenes[1].render.camera.is_none(),
        "a scene restored to no scene must not keep a stale camera"
    );
    assert!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .unwrap()
            .meshes()
            .iter()
            .any(|layer| layer.id() == layer_id)
    );

    app.navigate_workspace_history(source, HistoryDirection::Redo)
        .unwrap();
    assert!(app.workspace.scenes[1].render.camera.is_some());
    assert!(
        app.workspace.scenes[1]
            .document
            .scene
            .as_ref()
            .unwrap()
            .meshes()
            .iter()
            .any(|layer| layer.id() == layer_id)
    );
}

#[test]
fn undo_commits_while_pointer_button_is_fenced() {
    let (mut app, source, layer_id, _) = app_with_layer();
    let destination = move_to_new_scene(&mut app, source, layer_id);
    let target = scene(&app, destination).target();
    app.workspace
        .input
        .begin_camera_gesture(target, GestureKind::CameraOrbit);
    let _ = app.workspace.input.escape(PointerButtons {
        primary: true,
        ..PointerButtons::default()
    });
    app.workspace.scenes[0]
        .render
        .invalidation
        .consume_live_scene();

    app.navigate_workspace_history(destination, HistoryDirection::Undo)
        .unwrap();
    assert_eq!(app.workspace.scenes.len(), 1);
    assert_eq!(
        app.workspace.layout,
        WorkspaceLayout::single(app.workspace.scenes[0].pane),
        "the restored single layout stays on the surviving pane while activation defers"
    );
    assert!(
        !app.ensure_single_layout_matches_active(),
        "a fenced stale active pane must not retarget the visible pane"
    );
    assert_eq!(
        app.workspace.layout,
        WorkspaceLayout::single(app.workspace.scenes[0].pane)
    );
    assert!(
        app.workspace.scenes[0]
            .render
            .invalidation
            .live_scene_stale()
    );
}
