//! Align measurement authority tests: when maps and refined matches may change.

use std::sync::Arc;

use eframe::egui;

use crate::align::panel::AlignTab;
use crate::align::state::AlignOverlay;
use crate::app::align::test_support::app_with_a_landed_fit;
use crate::app::test_support::{named_scene, push_named_layer, test_app};
use crate::i18n::message_id;

use super::authority::{placeholder_colors, wait_until_idle};

#[test]
fn dropping_a_stale_map_also_drops_the_work_behind_it() {
    let (mut app, _moving_id, _fixed_id) = app_with_a_landed_fit("align-stale-map-drops-work");
    let generation = app
        .active_context()
        .expect("live test scene")
        .align_worker_mut()
        .generation();
    app.active_context()
        .expect("live test scene")
        .run_align_measure();

    // Wait until the completion is queued.
    assert!(wait_until_idle(&app), "the measurement never ran");

    let reason = app.ui.locale.tr(message_id!("align-status-scan-changed"));
    app.active_context()
        .expect("live test scene")
        .invalidate_deviation_map(&reason);

    let worker = app.workspace.scenes[0]
        .tools
        .align
        .worker
        .as_ref()
        .expect("worker");
    assert!(
        worker.generation() > generation,
        "the abandoned job's generation has to move"
    );
    assert!(
        worker.drain().is_empty(),
        "a completion for the pose the map described must not survive the drop"
    );

    // Positive control: the worker still takes work and publishes.
    app.active_context()
        .expect("live test scene")
        .mark_fitted_for_tests();
    app.workspace.scenes[0].tools.align.settings.show_deviation = true;
    app.active_context()
        .expect("live test scene")
        .run_align_measure();
    assert!(wait_until_idle(&app), "the second measurement never ran");
    assert!(
        !app.workspace.scenes[0]
            .tools
            .align
            .worker
            .as_ref()
            .expect("worker")
            .drain()
            .is_empty(),
        "a measurement of the current pose does come back"
    );
}

#[test]
fn measurement_requires_a_landed_refined_match() {
    let (mut app, _moving_id, _fixed_id) = app_with_a_landed_fit("align-measure-authority");

    app.workspace.scenes[0].tools.align.fitted = None;
    app.active_context()
        .expect("live test scene")
        .run_align_measure();
    assert!(
        app.workspace.scenes[0].tools.align.status.is_none(),
        "with no landed refined match there is nothing to measure and nothing to say"
    );
    assert!(
        !app.workspace.scenes[0]
            .tools
            .align
            .worker
            .as_ref()
            .expect("worker")
            .is_busy(),
        "and no job may be submitted"
    );

    app.active_context()
        .expect("live test scene")
        .mark_fitted_for_tests();
    app.active_context()
        .expect("live test scene")
        .run_align_measure();
    assert_eq!(
        app.workspace.scenes[0].tools.align.status.as_deref(),
        Some(app.ui.locale.tr(message_id!("align-job-measure")).as_str()),
        "the same call does submit once the refined match has landed"
    );
}

#[test]
fn a_click_that_turns_the_pair_around_invalidates_the_fit() {
    let (mut app, moving_id, _fixed_id) = app_with_a_landed_fit("align-swap-invalidates");
    let colors = placeholder_colors(&app, moving_id);
    assert!(
        app.active_context()
            .expect("live test scene")
            .apply_deviation_colors(colors),
        "the map is up"
    );
    app.workspace.scenes[0].tools.align.rejected = vec![0];
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Map
    );

    let status = app.ui.locale.tr(message_id!("align-status-turned"));
    app.active_context()
        .expect("live test scene")
        .adopt_swapped_roles(status);

    assert!(
        app.workspace.scenes[0].tools.align.fitted.is_none(),
        "a fit measured one way round is not a fit for the pair the other way round"
    );
    assert!(!app.workspace.scenes[0].tools.align.settings.show_deviation);
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Nothing,
        "the directional colours belong to the old order"
    );
    assert!(
        app.workspace.scenes[0].tools.align.rejected.is_empty(),
        "outlier marks name pairs of the fit that just stopped describing this pair"
    );
}

#[test]
fn optimizer_setting_changes_drop_the_refined_authority() {
    let (mut app, moving_id, _fixed_id) = app_with_a_landed_fit("align-optimizer-authority");
    let colors = placeholder_colors(&app, moving_id);
    assert!(
        app.active_context()
            .expect("live test scene")
            .apply_deviation_colors(colors),
        "the map is up"
    );

    let reason = app.ui.locale.tr(message_id!("align-status-scan-changed"));
    app.active_context()
        .expect("live test scene")
        .forget_align_fit(&reason);

    assert!(
        app.workspace.scenes[0].tools.align.fitted.is_none(),
        "an optimizer change revokes the refined match"
    );
    assert!(!app.workspace.scenes[0].tools.align.settings.show_deviation);
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Nothing
    );
    assert!(
        app.workspace.scenes[0].tools.align.status.is_some(),
        "the operator is told why the reading went away"
    );
}

#[test]
fn a_settings_change_abandons_a_running_fit_without_waiting_for_a_claim() {
    let (mut app, _moving_id, _fixed_id) = app_with_a_landed_fit("align-abandon-running");
    let before = app.workspace.scenes[0]
        .tools
        .align
        .worker
        .as_ref()
        .expect("worker")
        .generation();

    app.active_context()
        .expect("live test scene")
        .abandon_align_jobs();

    let after = app.workspace.scenes[0]
        .tools
        .align
        .worker
        .as_ref()
        .expect("worker")
        .generation();
    assert!(
        after > before,
        "abandoning must move the generation at once, with no wait on the worker"
    );
}

#[test]
fn returning_to_automatic_does_not_measure_implicitly() {
    let (mut app, moving_id, _fixed_id) = app_with_a_landed_fit("align-return-automatic");
    let colors = placeholder_colors(&app, moving_id);
    assert!(
        app.active_context()
            .expect("live test scene")
            .apply_deviation_colors(colors),
        "a map is up to be dropped"
    );
    app.workspace.scenes[0].tools.align.tab = AlignTab::Automatically;

    app.active_context()
        .expect("live test scene")
        .settle_align_tab_change();

    assert!(
        app.workspace.scenes[0].tools.align.fitted.is_none(),
        "the old refined match does not survive the tab change"
    );
    assert!(!app.workspace.scenes[0].tools.align.settings.show_deviation);
    assert_ne!(
        app.workspace.scenes[0].tools.align.status.as_deref(),
        Some(app.ui.locale.tr(message_id!("align-job-measure")).as_str()),
        "returning to the tab must not submit a measurement"
    );
    assert!(
        !app.workspace.scenes[0]
            .tools
            .align
            .worker
            .as_ref()
            .expect("worker")
            .is_busy(),
        "and nothing is left running as if a measurement had been asked for"
    );
}

#[test]
fn removing_a_named_layer_revokes_refined_authority() {
    let mut app = test_app("align-remove-named-layer");
    let mut scene = named_scene("lower", 0.0);
    let fixed_id = scene.meshes()[0].id();
    let moving_id = push_named_layer(&mut scene, "upper", 5.0);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    app.workspace.scenes[0].tools.align.tool.arm();
    app.workspace.scenes[0]
        .tools
        .align
        .tool
        .imply_pair(&[moving_id, fixed_id]);
    app.active_context()
        .expect("live test scene")
        .mark_fitted_for_tests();
    app.workspace.scenes[0].tools.align.settings.show_deviation = true;
    app.workspace.scenes[0].tools.align.rejected = vec![0];

    let mut scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .as_ref()
        .clone();
    let remove_index = scene
        .meshes()
        .iter()
        .position(|entry| entry.id() == moving_id)
        .expect("the moving layer");
    scene.remove(remove_index);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput::default(), |ui| {
        let response = ui.allocate_response(egui::vec2(400.0, 400.0), egui::Sense::click());
        let ctx = ui.ctx().clone();
        let _ = app
            .active_context()
            .expect("live test scene")
            .show_align_tool_overlay(ui, &response, false, &ctx);
    })
    .drop_without_applying_deltas();

    assert!(
        app.workspace.scenes[0].tools.align.fitted.is_none(),
        "a named layer that left the scene cannot still hold a refined match"
    );
    assert!(
        app.workspace.scenes[0].tools.align.rejected.is_empty(),
        "outlier marks indexing the departed pair must go"
    );
    assert!(!app.workspace.scenes[0].tools.align.settings.show_deviation);
}

#[test]
fn tab_switch_with_the_brush_armed_does_not_measure() {
    let (mut app, _moving_id, _fixed_id) = app_with_a_landed_fit("tab-brush-measure");
    let mut scene = app.active_context().expect("live test scene");
    scene.tools.align.brush.set_armed(true);
    scene.refresh_marks_overlay();
    scene.tools.align.tab = AlignTab::Manually;
    scene.tools.align.brush.set_armed(false);
    scene.refresh_marks_overlay();
    scene.settle_align_tab_change();

    assert!(
        scene.tools.align.status.is_none(),
        "switching to the Manual tab must not leave a measurement status for work it discarded"
    );
}
