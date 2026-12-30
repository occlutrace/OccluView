//! Removing a layer from the panel while it holds edits that are not on disk.

use occluview_core::{Scene, SceneMeshId};

use crate::app::OccluViewApp;
use crate::app::test_support::{push_named_layer, scene_names};
use crate::layer_actions::{LayerContextAction, LayerContextRequest};
use crate::layers_overlay::LayerOverlayChanges;

use super::super::test_support::{click_control, frame, input_app};

const REMOVE_EDITED: &str = "Remove layer: edited";

/// Two layers, "edited" and "untouched", with the normals of the first one inverted.
fn app_with_an_edited_layer(ctx: &egui::Context) -> anyhow::Result<(OccluViewApp, SceneMeshId)> {
    ctx.enable_accesskit();
    let mut app = input_app(ctx);
    let mut scene = Scene::new();
    let edited = push_named_layer(&mut scene, "edited", 0.0);
    push_named_layer(&mut scene, "untouched", 2.0);
    app.active_context()
        .ok_or_else(|| anyhow::anyhow!("initial scene"))?
        .set_scene(scene, true);
    frame(&mut app, ctx, vec![]);
    frame(&mut app, ctx, vec![]);

    let mut context = app
        .active_context()
        .ok_or_else(|| anyhow::anyhow!("active scene"))?;
    let live = context
        .document
        .scene
        .clone()
        .ok_or_else(|| anyhow::anyhow!("two layers"))?;
    context.apply_layer_overlay_changes(
        live,
        &[],
        LayerOverlayChanges {
            context_request: Some(LayerContextRequest {
                index: 0,
                layer_id: edited,
                action: LayerContextAction::InvertNormals,
            }),
            ..LayerOverlayChanges::default()
        },
        ctx,
    );
    frame(&mut app, ctx, vec![]);
    anyhow::ensure!(
        app.workspace.scenes[0]
            .document
            .unsaved_edit_layer_ids
            .contains(&edited),
        "inverting normals is an unsaved edit"
    );
    Ok((app, edited))
}

#[test]
fn removing_a_layer_with_unsaved_edits_asks_first() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let (mut app, edited) = app_with_an_edited_layer(&ctx)?;

    click_control(&mut app, &ctx, REMOVE_EDITED)?;

    assert_eq!(
        scene_names(&app),
        ["edited", "untouched"],
        "the edited layer must stay until the prompt is answered"
    );
    assert!(app.ui.foreground_dialog_open(), "the prompt is a decision");
    assert!(
        app.workspace.scenes[0]
            .document
            .unsaved_edit_layer_ids
            .contains(&edited)
    );
    Ok(())
}

#[test]
fn canceling_the_removal_prompt_keeps_the_layer_and_its_unsaved_mark() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let (mut app, edited) = app_with_an_edited_layer(&ctx)?;

    click_control(&mut app, &ctx, REMOVE_EDITED)?;
    frame(&mut app, &ctx, vec![]);
    click_control(&mut app, &ctx, "Cancel")?;

    assert_eq!(scene_names(&app), ["edited", "untouched"]);
    assert!(!app.ui.foreground_dialog_open());
    assert!(
        app.workspace.scenes[0]
            .document
            .unsaved_edit_layer_ids
            .contains(&edited)
    );
    Ok(())
}

#[test]
fn discarding_in_the_removal_prompt_removes_only_that_layer() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let (mut app, _) = app_with_an_edited_layer(&ctx)?;

    click_control(&mut app, &ctx, REMOVE_EDITED)?;
    frame(&mut app, &ctx, vec![]);
    click_control(&mut app, &ctx, "Discard and remove")?;

    assert_eq!(scene_names(&app), ["untouched"]);
    assert!(!app.ui.foreground_dialog_open());
    assert!(!app.workspace.scenes[0].document.close_needs_guard());
    Ok(())
}

#[test]
fn a_layer_without_unsaved_edits_is_removed_at_once() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let (mut app, _) = app_with_an_edited_layer(&ctx)?;

    click_control(&mut app, &ctx, "Remove layer: untouched")?;

    assert_eq!(scene_names(&app), ["edited"]);
    assert!(!app.ui.foreground_dialog_open());
    Ok(())
}
