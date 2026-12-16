//! Sculpt tool and tab transition tests: remembered tool, leaving, hidden layers.

use std::sync::Arc;

use glam::{Affine3A, Vec3};
use occluview_core::test_support::coarse_ridge_mesh;
use occluview_core::{Scene, SceneMesh};

use crate::app::app_test_support::test_app;
use crate::mesh_editor::overlay;
use crate::sculpt::tool::SculptToolKind;

use super::super::test_support::{app_with_a_live_stroke, layer_mesh, sculpt_shadow_len};
use super::lifecycle::lay_densifying_dab;

#[test]
fn entering_sculpt_restores_the_remembered_tool_without_auto_arming_at_startup() {
    let (mut app, _) = app_with_a_live_stroke("sculpt-remembered-tool");
    app.workspace.scenes[0].tools.sculpt.stroke = None;
    app.workspace.scenes[0].tools.sculpt.armed = None;
    app.persistence.settings.last_sculpt_tool = SculptToolKind::Smooth;

    let ctx = app.ui.repaint_ctx.clone();
    app.active_context()
        .expect("live test scene")
        .switch_editor_tab(overlay::EditorTab::Sculpt, &ctx);

    assert_eq!(
        app.workspace.scenes[0].tools.sculpt.armed,
        Some(SculptToolKind::Smooth)
    );
}

#[test]
fn leaving_sculpt_tab_aborts_the_live_stroke_and_disarms() {
    let (mut app, layer_id) = app_with_a_live_stroke("sculpt-leave-tab");
    app.workspace.scenes[0].tools.editor_tab = overlay::EditorTab::Sculpt;
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    let committed_vertices = layer_mesh(&app, layer_id).vertices().len();
    lay_densifying_dab(&mut app);
    assert!(
        sculpt_shadow_len(&app) > committed_vertices,
        "the fixture must have a densified live preview"
    );

    let ctx = app.ui.repaint_ctx.clone();
    app.active_context()
        .expect("live test scene")
        .switch_editor_tab(overlay::EditorTab::EditMesh, &ctx);

    assert_eq!(
        app.workspace.scenes[0].tools.editor_tab,
        overlay::EditorTab::EditMesh
    );
    assert_eq!(
        app.workspace.scenes[0].tools.sculpt.armed, None,
        "leaving Sculpt disarms the brush"
    );
    assert!(
        app.workspace.scenes[0].tools.sculpt.stroke.is_none(),
        "leaving Sculpt drops the live stroke"
    );
    assert!(
        app.workspace.scenes[0].tools.sculpt.worker.is_none(),
        "the session is invalidated with the stroke"
    );
    assert_eq!(
        layer_mesh(&app, layer_id).vertices().len(),
        committed_vertices,
        "the uncommitted dab is not committed"
    );
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 0);
    assert!(
        !app.active_context()
            .expect("live test scene")
            .sculpt_has_live_work()
    );
}

#[test]
fn ensure_sculpt_session_for_layer_rejects_a_hidden_layer_with_a_live_session() {
    let (mut app, layer_id) = app_with_a_live_stroke("sculpt-hidden-session");
    let mut scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .as_ref()
        .clone();
    scene.meshes_mut()[0].visible = false;
    let scene = Arc::new(scene);
    assert!(
        !app.active_context()
            .expect("live test scene")
            .ensure_sculpt_session_for_layer(&scene, 0, layer_id)
    );
}

#[test]
fn arming_sculpt_on_a_nonuniform_layer_reports_the_scale() {
    let mut app = test_app("sculpt-arm-nonuniform");
    let mut scene = Scene::new();
    let index = scene.add(
        SceneMesh::new(coarse_ridge_mesh().expect("ridge mesh"))
            .with_transform(Affine3A::from_scale(Vec3::new(1.0, 2.0, 1.0))),
    );
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("scene");
    let entry = &scene.meshes()[index];
    assert!(
        app.workspace.scenes[0]
            .document
            .edit_mode
            .begin_face_selection(entry, scene.as_ref())
    );
    drop(scene);
    let ctx = app.ui.repaint_ctx.clone();
    app.active_context()
        .expect("live test scene")
        .toggle_sculpt_tool(SculptToolKind::AddRemove, &ctx);

    assert_eq!(
        app.workspace.scenes[0].tools.sculpt.armed,
        Some(SculptToolKind::AddRemove)
    );
    assert!(app.workspace.scenes[0].tools.sculpt.worker.is_none());
    assert_eq!(
        app.workspace.scenes[0].presentation.status_message,
        Some(
            app.ui
                .locale
                .tr(crate::i18n::message_id!("sculpt-nonuniform-scale"))
        ),
        "arming must explain the scale refusal, not claim preparation"
    );
}
