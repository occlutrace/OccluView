use super::*;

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
