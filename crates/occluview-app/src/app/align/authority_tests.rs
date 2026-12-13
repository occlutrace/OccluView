//! Tests for the align authority boundary: which result may change the scene,
//! and what a geometry change revokes.
//!
//! A `#[path]` child of `results.rs`, so it reaches the module's private apply path.
#![allow(clippy::expect_used, clippy::float_cmp, clippy::unwrap_used)]

use super::*;
use crate::align::align_worker::{AlignOutcome, AlignWorker};
use crate::app::app_test_support::{named_scene, push_named_layer, test_app};
use crate::app::OccluViewApp;
use glam::Vec3;
use occluview_align::{DeviationStats, DeviationSummary, Observability, Unmeasured};
use std::sync::Arc;
use std::time::Duration;

/// A live scene with an armed tool, one named pair, and a landed refined match.
pub(super) fn app_with_a_landed_fit(name: &str) -> (OccluViewApp, SceneMeshId, SceneMeshId) {
    let mut app = test_app(name);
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
    app.active_context()
        .expect("live test scene")
        .align_worker_mut();
    (app, moving_id, fixed_id)
}

/// Manual pose changes do not invalidate local point correspondences. Repeated
/// tab trips must leave the coarse fit available.
#[test]
fn manual_pose_changes_preserve_point_pairs_across_repeated_tab_trips() {
    let (mut app, moving_id, fixed_id) = app_with_a_landed_fit("align-manual-pairs");
    for (moving, fixed) in [
        (Vec3::new(0.1, 0.2, 0.0), Vec3::new(5.1, 0.2, 0.0)),
        (Vec3::new(0.2, 0.8, 0.0), Vec3::new(5.2, 0.8, 0.0)),
    ] {
        app.workspace.scenes[0]
            .tools
            .align
            .tool
            .click(crate::align::align_tool::AlignPoint {
                layer: moving_id,
                local: moving,
                normal: Vec3::Z,
            });
        app.workspace.scenes[0]
            .tools
            .align
            .tool
            .click(crate::align::align_tool::AlignPoint {
                layer: fixed_id,
                local: fixed,
                normal: Vec3::Z,
            });
    }
    assert_eq!(app.workspace.scenes[0].tools.align.tool.pairs().len(), 2);
    let pairs = app.workspace.scenes[0].tools.align.tool.pairs().to_vec();

    app.workspace.scenes[0].tools.align.tab = crate::align::align_panel::AlignTab::Manually;
    app.active_context()
        .expect("live test scene")
        .settle_align_tab_change();
    let mut scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .as_ref()
        .clone();
    let moving = scene
        .meshes_mut()
        .iter_mut()
        .find(|entry| entry.id() == moving_id)
        .expect("moving scan");
    moving.transform =
        glam::Affine3A::from_translation(Vec3::new(0.0, 0.3, -0.2)) * moving.transform;
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    for tab in [
        crate::align::align_panel::AlignTab::Automatically,
        crate::align::align_panel::AlignTab::Manually,
        crate::align::align_panel::AlignTab::Automatically,
    ] {
        app.workspace.scenes[0].tools.align.tab = tab;
        app.active_context()
            .expect("live test scene")
            .settle_align_tab_change();
        assert_eq!(
            app.workspace.scenes[0].tools.align.tool.pairs(),
            pairs,
            "manual tab trips must preserve local correspondences"
        );
        assert!(app.workspace.scenes[0].tools.align.tool.can_align());
    }
}

/// A worker failure drops its stale state while preserving the points and
/// leaving the automatic fit action eligible once the replacement is idle.
#[test]
fn a_failed_align_worker_recovers_without_disabling_the_coarse_fit() {
    let (mut app, moving_id, fixed_id) = app_with_a_landed_fit("align-failed-worker-recovery");
    for (moving, fixed) in [
        (Vec3::new(0.1, 0.2, 0.0), Vec3::new(5.1, 0.2, 0.0)),
        (Vec3::new(0.2, 0.8, 0.0), Vec3::new(5.2, 0.8, 0.0)),
    ] {
        app.workspace.scenes[0]
            .tools
            .align
            .tool
            .click(crate::align::align_tool::AlignPoint {
                layer: moving_id,
                local: moving,
                normal: Vec3::Z,
            });
        app.workspace.scenes[0]
            .tools
            .align
            .tool
            .click(crate::align::align_tool::AlignPoint {
                layer: fixed_id,
                local: fixed,
                normal: Vec3::Z,
            });
    }
    assert!(app.workspace.scenes[0].tools.align.tool.can_align());

    app.active_context()
        .expect("live test scene")
        .align_worker_mut()
        .poison_queue_for_tests();
    for _ in 0..200 {
        if app.workspace.scenes[0]
            .tools
            .align
            .worker
            .as_ref()
            .is_some_and(AlignWorker::has_failed)
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        app.workspace.scenes[0]
            .tools
            .align
            .worker
            .as_ref()
            .is_some_and(AlignWorker::has_failed),
        "the failure path must actually be reached"
    );

    app.active_context()
        .expect("live test scene")
        .drain_align_worker(&egui::Context::default());
    assert!(app.workspace.scenes[0].tools.align.worker.is_none());
    assert!(app.workspace.scenes[0].tools.align.tool.can_align());
    let replacement_is_healthy_and_idle = {
        let mut scene = app.active_context().expect("live test scene");
        let worker = scene.align_worker_mut();
        !worker.has_failed() && !worker.is_busy()
    };
    assert!(replacement_is_healthy_and_idle);
    assert!(
        app.workspace.scenes[0].tools.align.tool.can_align(),
        "a fresh idle worker leaves the fit gate open"
    );
}

/// A uniform placeholder colour for every vertex of the moving layer.
fn placeholder_colors(app: &OccluViewApp, moving_id: SceneMeshId) -> Vec<[u8; 4]> {
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("a scene");
    let count = scene
        .meshes()
        .iter()
        .find(|entry| entry.id() == moving_id)
        .expect("the moving layer")
        .mesh
        .vertices()
        .len();
    vec![[40, 90, 160, 255]; count]
}

fn sample_stats() -> DeviationStats {
    DeviationStats {
        measured: 64,
        unmeasured: Unmeasured::default(),
        summary: Some(DeviationSummary {
            within_tolerance: 0.9,
            mean_abs: 0.02,
            rms: 0.03,
            median: 0.01,
            p95: 0.05,
            max_abs: 0.08,
        }),
    }
}

// `apply_measured_outcome` takes `Option<Observability>`; this fixture is the `Some` case.
#[allow(clippy::unnecessary_wraps)]
fn observability_fixture() -> Option<Observability> {
    Some(Observability {
        sensitivity: [1.0; 6],
        blind_rotation: glam::DVec3::ZERO,
        blind_translation: glam::DVec3::ZERO,
        pivot: glam::DVec3::ZERO,
        samples: 64,
    })
}

/// A structural change to a paired scan revokes the whole fit: the outlier marks
/// index pairs of the fit that is gone.
#[test]
fn a_geometry_change_forgets_the_whole_fit() {
    let (mut app, moving_id, _fixed_id) = app_with_a_landed_fit("align-geometry-change");
    app.workspace.scenes[0].tools.align.rejected = vec![0, 1];
    let colors = placeholder_colors(&app, moving_id);
    assert!(
        app.active_context()
            .expect("live test scene")
            .apply_deviation_colors(colors),
        "the map is up"
    );
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Map
    );
    assert!(app
        .active_context()
        .expect("live test scene")
        .align_overlay_is_up());

    app.active_context()
        .expect("live test scene")
        .invalidate_alignment_for_geometry_changes(&[moving_id]);

    assert!(
        app.workspace.scenes[0].tools.align.rejected.is_empty(),
        "marks that name the pairs of a fit that no longer describes this surface \
         must not survive it"
    );
    assert!(
        app.workspace.scenes[0].tools.align.fitted.is_none(),
        "a fit measured against the old surface is not a refined match for this one"
    );
    assert!(!app.workspace.scenes[0].tools.align.settings.show_deviation);
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Nothing,
        "the colours describe the old surface"
    );
    assert!(!app
        .active_context()
        .expect("live test scene")
        .align_overlay_is_up());
    let reason = app
        .ui
        .locale
        .tr(crate::i18n::message_id!("align-status-scan-changed"));
    assert_eq!(
        app.workspace.scenes[0].tools.align.status.as_deref(),
        Some(
            app.ui
                .locale
                .tr_with(
                    crate::i18n::message_id!("align-status-remeasure"),
                    &[("reason", &reason)]
                )
                .as_str()
        ),
        "the operator is told to measure again, and why"
    );
}

/// An overtaken result is never applied: the first result commits a pose, so the
/// second would add a history step for a state that has already been replaced.
#[test]
fn a_result_the_operator_has_overtaken_is_never_applied() {
    let (mut app, _moving_id, _fixed_id) = app_with_a_landed_fit("align-overtaken-result");
    let first = Rigid::new(glam::DQuat::IDENTITY, glam::DVec3::new(1.0, 0.0, 0.0));
    let second = Rigid::new(glam::DQuat::IDENTITY, glam::DVec3::new(0.0, 9.0, 0.0));

    let mut scene = app.active_context().expect("live test scene");
    scene.tools.align.pending_fit = scene.current_fit_key();
    let worker = scene.align_worker_mut();
    let generation = worker.generation();
    worker.publish_for_tests(
        generation,
        AlignOutcome::Candidates(fit_tests::candidate_result(first)),
    );
    worker.publish_for_tests(
        generation,
        AlignOutcome::Candidates(fit_tests::candidate_result(second)),
    );
    scene.drain_align_worker(&egui::Context::default());

    assert_eq!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()[1]
            .transform,
        first.to_affine(),
        "the first result lands; the second belongs to the state before it"
    );
    assert_eq!(
        app.workspace.scenes[0].document.edit_mode.undo_len(),
        1,
        "one applied result is one history step"
    );
}

/// A measurement that finishes after the map was hidden, or after the fit was
/// revoked, must not reopen it.
#[test]
fn late_measurement_cannot_reopen_hidden_or_unrefined_map() {
    let (mut app, moving_id, _fixed_id) = app_with_a_landed_fit("align-late-measurement");
    let colors = placeholder_colors(&app, moving_id);

    // The map was hidden while the job was in flight.
    app.workspace.scenes[0].tools.align.settings.show_deviation = false;
    app.active_context()
        .expect("live test scene")
        .apply_measured_outcome(
            colors.clone(),
            sample_stats(),
            observability_fixture(),
            0.2,
        );
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Nothing
    );
    assert!(
        !app.active_context()
            .expect("live test scene")
            .align_overlay_is_up(),
        "a hidden map stays hidden"
    );
    assert!(!app.workspace.scenes[0].tools.align.settings.show_deviation);
    assert!(
        app.workspace.scenes[0].tools.align.status.is_none(),
        "and no reading is reported for a map the operator did not ask to see"
    );

    // The refined claim went away under the running job.
    app.workspace.scenes[0].tools.align.settings.show_deviation = true;
    app.workspace.scenes[0].tools.align.fitted = None;
    app.active_context()
        .expect("live test scene")
        .apply_measured_outcome(colors, sample_stats(), observability_fixture(), 0.2);
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Nothing
    );
    assert!(!app
        .active_context()
        .expect("live test scene")
        .align_overlay_is_up());
    assert!(
        app.workspace.scenes[0].tools.align.status.is_none(),
        "a measurement with no landed refined match behind it reports nothing"
    );

    // Positive control: an authorized call paints, so the refusals cannot pass on a no-op.
    app.active_context()
        .expect("live test scene")
        .mark_fitted_for_tests();
    let colors = placeholder_colors(&app, moving_id);
    app.active_context()
        .expect("live test scene")
        .apply_measured_outcome(colors, sample_stats(), observability_fixture(), 0.2);
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Map
    );
    assert_eq!(
        app.workspace.scenes[0].tools.align.status.as_deref(),
        Some(
            app.ui
                .locale
                .text(crate::i18n::message_id!("align-status-measured"))
                .as_str()
        )
    );
}

/// A measurement that produced no numbers is not painted. The colours would be
/// the only thing on screen, and they would say nothing.
#[test]
fn a_measurement_with_no_summary_is_not_painted_on_the_scan() {
    let (mut app, moving_id, _fixed_id) = app_with_a_landed_fit("align-no-summary");
    let stats = DeviationStats {
        measured: 4,
        unmeasured: Unmeasured {
            out_of_reach: 2,
            ..Unmeasured::default()
        },
        summary: None,
    };

    let colors = placeholder_colors(&app, moving_id);
    app.active_context()
        .expect("live test scene")
        .apply_measured_outcome(colors, stats, observability_fixture(), 0.2);

    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Nothing,
        "a map with no summary behind it must not reach the scan"
    );
    assert!(!app
        .active_context()
        .expect("live test scene")
        .align_overlay_is_up());
    assert!(
        !app.workspace.scenes[0].tools.align.settings.show_deviation,
        "the toggle must not claim a map is up"
    );
    assert_eq!(
        app.workspace.scenes[0].tools.align.deviation_stats,
        Some(stats),
        "the counts that explain the refusal are still reported"
    );
    assert_eq!(
        app.workspace.scenes[0].tools.align.status.as_deref(),
        Some(
            app.ui
                .locale
                .text(crate::i18n::message_id!("align-status-no-summary"))
                .as_str()
        )
    );
}

/// Dropping a stale map also abandons the job behind it, which would otherwise
/// recreate the reading.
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

    // Wait for the job to finish and publish: the queue is empty and nothing is
    // running exactly when its completion is waiting to be drained.
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let worker = app.workspace.scenes[0]
            .tools
            .align
            .worker
            .as_ref()
            .expect("worker");
        if !worker.is_busy() {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the measurement never ran"
        );
        std::thread::sleep(Duration::from_millis(1));
    }

    let reason = app
        .ui
        .locale
        .tr(crate::i18n::message_id!("align-status-scan-changed"));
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

    // Positive control: the worker still takes work and publishes, so the drain above is not an empty worker.
    app.active_context()
        .expect("live test scene")
        .mark_fitted_for_tests();
    app.workspace.scenes[0].tools.align.settings.show_deviation = true;
    app.active_context()
        .expect("live test scene")
        .run_align_measure();
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let worker = app.workspace.scenes[0]
            .tools
            .align
            .worker
            .as_ref()
            .expect("worker");
        if !worker.is_busy() {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the second measurement never ran"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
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

/// A measurement needs a landed refined match. Naming two scans is not one, and
/// submitting anyway would colour the scan from a fit that never ran.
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
        Some(
            app.ui
                .locale
                .text(crate::i18n::message_id!("align-job-measure"))
                .as_str()
        ),
        "the same call does submit once the refined match has landed"
    );
}

/// A click that reverses the pair roles revokes the fit and its marks, not just
/// the labels.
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

    let status = app
        .ui
        .locale
        .tr(crate::i18n::message_id!("align-status-turned"));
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

/// An optimizer setting drops the landed match and its map; the predicate itself
/// is covered elsewhere.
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

    let reason = app
        .ui
        .locale
        .tr(crate::i18n::message_id!("align-status-scan-changed"));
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

/// A setting change abandons the running fit at once: a result from the old
/// setting must not land on the new one.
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

/// Returning to the automatic tab restores controls only; the measured pose is
/// gone, so no measurement is submitted.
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
    app.workspace.scenes[0].tools.align.tab = crate::align::align_panel::AlignTab::Automatically;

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
        Some(
            app.ui
                .locale
                .text(crate::i18n::message_id!("align-job-measure"))
                .as_str()
        ),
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
