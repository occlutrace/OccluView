//! Ctrl+wheel strength change while the sculpt session is being prepared.

#![expect(
    clippy::float_cmp,
    reason = "Wheel tests compare exact catalog strength values."
)]

use std::sync::Arc;

use occluview_core::test_support::coarse_ridge_mesh;
use occluview_core::{Scene, SceneMesh};

use super::super::test_support::sculpt_strength_wheel_frame;
use crate::app::test_support::test_app;
use crate::app::workspace::id::SceneKey;
use crate::mesh_editor::overlay;
use crate::sculpt::tool::SculptToolKind;

#[test]
fn modified_wheel_changes_strength_while_preparing() {
    let mut app = test_app("sculpt-wheel-preparing");
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(
        coarse_ridge_mesh().expect("the fixture needs a sculptable mesh"),
    ));
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("a scene");
    let entry = &scene.meshes()[index];
    assert!(
        app.workspace.scenes[0]
            .document
            .edit_mode
            .begin_face_selection(entry, scene.as_ref()),
        "the fixture needs an open edit session"
    );
    drop(scene);

    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    app.active_context()
        .expect("live test scene")
        .prepare_armed_sculpt_session();
    assert!(
        app.workspace.scenes[0].tools.sculpt.is_busy(),
        "the fixture must keep the preparation pending, so Sculpt is busy"
    );

    let ctx = app.ui.repaint_ctx.clone();
    let before = overlay::sculpt_strength(&ctx, SceneKey::INITIAL, SculptToolKind::AddRemove);
    assert_eq!(before, SculptToolKind::AddRemove.default_strength());

    assert!(
        sculpt_strength_wheel_frame(&mut app, &ctx, 50.0),
        "the modified wheel is consumed while the session prepares"
    );
    assert_eq!(
        overlay::sculpt_strength(&ctx, SceneKey::INITIAL, SculptToolKind::AddRemove),
        0.45,
        "Ctrl+wheel must change strength while the armed session prepares"
    );
}
