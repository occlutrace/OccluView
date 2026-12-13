#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::expect_used,
    clippy::unwrap_used
)]

use super::super::*;
use super::lifecycle_tests::app_with_a_live_stroke;

/// An export started while a Sculpt stroke is still changing geometry must not
/// write anything. The scene only advances to a stroke's result when its
/// worker lands, so an export during the stroke would write the pre-stroke
/// geometry and report success. All three export entry points read the same
/// scene and must tell the operator to finish the stroke instead.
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
                .text(crate::i18n::message_id!("edit-session-busy"))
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
                .text(crate::i18n::message_id!("edit-session-busy"))
                .as_str()
        )
    );

    // With no stroke in flight the guard is silent, so it cannot block the
    // ordinary export path it is there to protect.
    let (mut app, _) = app_with_a_live_stroke("export-during-stroke-idle");
    app.workspace.scenes[0].tools.sculpt.stroke = None;
    app.workspace.scenes[0].document.unsaved_sculpt_stroke = false;
    let ctx = app.ui.repaint_ctx.clone();
    assert!(!app
        .active_context()
        .expect("live test scene")
        .refuse_export_during_stroke(&ctx));
}
