use super::*;

#[test]
fn a_map_carried_into_a_scene_install_is_not_left_on_screen() {
    let (mut app, moving, _fixed) = app_with_a_pair("align-map-not-restored");
    assert!(
        app.active_context()
            .expect("live test scene")
            .attach_overlay_colors(moving, vec![[7, 7, 7, 255]; 3], AlignOverlay::Map)
    );
    let snapshot = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("a scene")
        .as_ref()
        .clone();
    assert_eq!(
        snapshot
            .meshes()
            .iter()
            .find(|entry| entry.id() == moving)
            .and_then(SceneMesh::overlay_kind),
        Some(OverlayKind::Measured),
        "the snapshot carries the map, as a history step taken now would"
    );

    app.active_context()
        .expect("live test scene")
        .set_scene(snapshot, false);

    assert_eq!(layer_entry(&app, moving).overlay_kind(), None);
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Nothing
    );
}

#[test]
fn attaching_nothing_as_an_overlay_is_refused() {
    let (mut app, moving, _fixed) = app_with_a_pair("align-overlay-nothing");
    assert!(
        !app.active_context()
            .expect("live test scene")
            .attach_overlay_colors(moving, vec![[1, 2, 3, 255]; 3], AlignOverlay::Nothing)
    );
    assert!(
        !app.active_context()
            .expect("live test scene")
            .align_overlay_is_up()
    );
    assert_eq!(layer_entry(&app, moving).overlay_kind(), None);
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Nothing
    );
}

#[test]
fn attaching_a_color_array_shorter_than_the_layer_is_refused() {
    let (mut app, moving, _fixed) = app_with_a_pair("align-overlay-count");
    assert!(
        !app.active_context()
            .expect("live test scene")
            .attach_overlay_colors(moving, vec![[1, 2, 3, 255]; 2], AlignOverlay::Map)
    );
    assert!(
        !app.active_context()
            .expect("live test scene")
            .align_overlay_is_up()
    );
    assert_eq!(layer_entry(&app, moving).overlay_kind(), None);
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Nothing
    );
}

#[test]
fn detaching_the_last_mark_overlay_clears_the_overlay_state() {
    let (mut app, moving, fixed) = app_with_a_pair("align-detach-last-mark-overlay");
    assert!(
        app.active_context()
            .expect("live test scene")
            .attach_overlay_colors(moving, vec![[1, 2, 3, 255]; 3], AlignOverlay::Marks)
    );
    assert!(
        app.active_context()
            .expect("live test scene")
            .attach_overlay_colors(fixed, vec![[1, 2, 3, 255]; 3], AlignOverlay::Marks)
    );

    app.active_context()
        .expect("live test scene")
        .detach_overlay(moving);
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Marks
    );
    assert!(
        app.active_context()
            .expect("live test scene")
            .align_overlay_is_up()
    );

    app.active_context()
        .expect("live test scene")
        .detach_overlay(fixed);
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Nothing
    );
    assert!(
        !app.active_context()
            .expect("live test scene")
            .align_overlay_is_up()
    );
}
