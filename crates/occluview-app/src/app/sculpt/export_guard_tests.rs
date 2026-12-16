//! Export guard tests: every export path refuses while a sculpt stroke is in flight.

#![allow(clippy::expect_used)]

use crate::layer_actions::{LayerContextAction, LayerContextRequest};

use super::test_support::app_with_a_live_stroke;

#[test]
fn every_export_path_refuses_while_a_stroke_is_in_flight() {
    let (mut app, layer_id) = app_with_a_live_stroke("export-during-stroke-layer");
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("scene");
    let paths = app.workspace.scenes[0].document.current_paths.clone();
    let request = LayerContextRequest {
        index: 0,
        layer_id,
        action: LayerContextAction::ExportLayer,
    };
    assert!(
        !app.active_context()
            .expect("live test scene")
            .save_layer_export_dialog(scene.as_ref(), &paths, request),
        "a layer export during a live stroke must be refused"
    );
    assert_eq!(
        app.workspace.scenes[0]
            .presentation
            .status_message
            .as_deref(),
        Some(
            app.ui
                .locale
                .tr(crate::i18n::message_id!("edit-session-busy"))
                .as_str()
        ),
        "and the operator must be told why"
    );

    let (mut app, _) = app_with_a_live_stroke("export-during-stroke-scene");
    let ctx = app.ui.repaint_ctx.clone();
    assert!(
        app.active_context()
            .expect("live test scene")
            .refuse_export_during_stroke(&ctx),
        "the scene paths must refuse the same way"
    );
    assert_eq!(
        app.workspace.scenes[0]
            .presentation
            .status_message
            .as_deref(),
        Some(
            app.ui
                .locale
                .tr(crate::i18n::message_id!("edit-session-busy"))
                .as_str()
        )
    );

    let (mut app, _) = app_with_a_live_stroke("export-during-stroke-merged-scene");
    app.active_context()
        .expect("live test scene")
        .save_scene_dialog();
    assert_eq!(
        app.workspace.scenes[0]
            .presentation
            .status_message
            .as_deref(),
        Some(
            app.ui
                .locale
                .tr(crate::i18n::message_id!("edit-session-busy"))
                .as_str()
        ),
        "a merged scene export during a live stroke must be refused"
    );
    assert!(app.ui.app_error.is_none());

    let (mut app, _) = app_with_a_live_stroke("export-during-stroke-each-layer");
    app.active_context()
        .expect("live test scene")
        .save_each_layer_dialog();
    assert_eq!(
        app.workspace.scenes[0]
            .presentation
            .status_message
            .as_deref(),
        Some(
            app.ui
                .locale
                .tr(crate::i18n::message_id!("edit-session-busy"))
                .as_str()
        ),
        "a per-layer export during a live stroke must be refused"
    );
    assert!(app.ui.app_error.is_none());

    // The guard stays silent when no stroke is in flight.
    let (mut app, _) = app_with_a_live_stroke("export-during-stroke-idle");
    app.workspace.scenes[0].tools.sculpt.stroke = None;
    app.workspace.scenes[0].document.unsaved_sculpt_stroke = false;
    let ctx = app.ui.repaint_ctx.clone();
    assert!(
        !app.active_context()
            .expect("live test scene")
            .refuse_export_during_stroke(&ctx)
    );
}
