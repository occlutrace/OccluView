//! Outcome application and fit invalidation, using synthetic meshes.

use glam::{Affine3A, DQuat, DVec3, Mat3, Vec3};
use occluview_align::{
    AlignmentInputError, Completion, Confidence, FitRejection, InputField, Orientation,
    RefinementTermination, Rigid,
};

use crate::align::markings::MaskCommand;
use crate::align::panel::AlignTab;
use crate::align::worker::{AlignFailure, AlignOutcome};
use crate::app::OccluViewApp;
use crate::i18n::{MessageId, message_id};

use super::super::super::test_support::{
    app_with_a_landed_fit, app_with_a_pair, candidate_result, layer_pose,
};

fn status_is(app: &OccluViewApp, key: MessageId) -> bool {
    app.workspace.scenes[0].tools.align.status.as_deref() == Some(app.ui.locale.tr(key).as_str())
}

/// Best fit matching applies the best pose at once and requests its heatmap, as one undo step.
#[test]
fn a_best_fit_result_is_applied_at_once_with_its_heatmap() {
    for confidence in [
        Confidence::Weak,
        Confidence::Probable,
        Confidence::Ambiguous,
        Confidence::Verified,
    ] {
        let (mut app, moving, _) = app_with_a_pair("best-fit-applied-at-once");
        let authored = Affine3A::from_mat3_translation(
            Mat3::from_cols(Vec3::new(1.2, 0., 0.), Vec3::new(0.1, 0.9, 0.), Vec3::Z),
            Vec3::new(4., -2., 1.),
        );
        app.workspace.scenes[0]
            .document
            .live_scene_mut()
            .unwrap()
            .meshes_mut()[1]
            .transform = authored;
        app.workspace.scenes[0].tools.align.settings.show_deviation = false;
        let pose = Rigid::new(DQuat::from_rotation_y(0.1), DVec3::new(0.5, -0.2, 0.1));
        let expected = pose.to_affine() * authored;
        let mut result = candidate_result(pose);
        result.candidates[0].confidence = confidence;
        // A lower-ranked rival must not be applied.
        let mut rival = result.candidates[0].clone();
        rival.id.proposal = 1;
        rival.pose = Rigid::new(DQuat::IDENTITY, DVec3::new(40., 0., 0.));
        result.candidates.push(rival);

        let mut scene = app.active_context().unwrap();
        scene.land_fit_for_tests(AlignOutcome::Candidates(result));

        assert_eq!(scene.document.edit_mode.undo_len(), 1);
        assert_eq!(
            scene.tools.align.fitted.as_ref().unwrap().confidence,
            confidence
        );
        assert!(scene.alignment_measurement_ready());
        assert!(
            scene.tools.align.settings.show_deviation,
            "a landed fit shows its heatmap without being asked"
        );
        assert!(scene.document.has_unsaved_mesh_edits());
        for (a, b) in layer_pose(&app, moving)
            .to_cols_array()
            .into_iter()
            .zip(expected.to_cols_array())
        {
            assert!((a - b).abs() <= 1e-5);
        }

        let mut scene = app.active_context().unwrap();
        scene.apply_history_navigation_now(false, &egui::Context::default());
        assert_eq!(layer_pose(&app, moving), authored);
        assert!(app.workspace.scenes[0].tools.align.fitted.is_none());
        assert!(!app.workspace.scenes[0].tools.align.settings.show_deviation);
    }
}

#[test]
fn a_point_fit_moves_the_scan_without_claiming_a_surface_fit() {
    let (mut app, moving, _) = app_with_a_pair("point-fit-applied-at-once");
    let correction = Rigid::new(DQuat::from_rotation_z(0.2), DVec3::new(1., 2., -0.5));
    let mut scene = app.active_context().unwrap();
    scene.mark_fitted_for_tests();
    scene.tools.align.settings.show_deviation = true;
    scene.land_fit_for_tests(AlignOutcome::Aligned {
        correction,
        rejected: vec![2],
    });

    assert_eq!(scene.document.edit_mode.undo_len(), 1);
    assert_eq!(scene.tools.align.rejected, vec![2]);
    assert!(scene.tools.align.fitted.is_none());
    assert!(!scene.tools.align.settings.show_deviation);
    assert!(!scene.alignment_measurement_ready());
    assert_eq!(layer_pose(&app, moving), correction.to_affine());
    assert!(status_is(&app, message_id!("align-status-aligned")));
}

#[test]
fn a_result_for_a_changed_pair_is_dropped() {
    for stale in 0..6 {
        let (mut app, moving, _) = app_with_a_pair("stale-fit-dropped");
        let mut scene = app.active_context().unwrap();
        scene.tools.align.pending_fit = scene.current_fit_key();
        let before = match stale {
            0 => {
                scene.document.content_revision += 1;
                Affine3A::IDENTITY
            }
            1 => {
                let moved = Affine3A::from_translation(Vec3::Y);
                scene.document.live_scene_mut().unwrap().meshes_mut()[1].transform = moved;
                moved
            }
            2 => {
                scene.document.live_scene_mut().unwrap().meshes_mut()[0].visible = false;
                Affine3A::IDENTITY
            }
            3 => {
                scene.tools.align.settings.influence_radius_mm = 0.3;
                Affine3A::IDENTITY
            }
            4 => {
                scene.tools.align.tool.swap_roles();
                Affine3A::IDENTITY
            }
            _ => {
                scene.tools.align.settings.orientation = Orientation::Ignored;
                Affine3A::IDENTITY
            }
        };
        let worker = scene.align_worker_mut();
        worker.publish_for_tests(
            worker.generation(),
            AlignOutcome::Candidates(candidate_result(Rigid::new(DQuat::IDENTITY, DVec3::X))),
        );
        scene.drain_align_worker(&egui::Context::default());

        assert_eq!(scene.document.edit_mode.undo_len(), 0, "case {stale}");
        assert!(scene.tools.align.fitted.is_none(), "case {stale}");
        assert!(scene.tools.align.pending_fit.is_none(), "case {stale}");
        assert_eq!(layer_pose(&app, moving), before, "case {stale}");
        assert!(
            status_is(&app, message_id!("align-fit-outdated")),
            "case {stale}"
        );
    }
}

#[test]
fn every_pair_change_and_tab_switch_drops_the_landed_fit() {
    for change in 0..4 {
        let (mut app, moving, _) = app_with_a_pair("fitted-map-invalidation");
        let mut scene = app.active_context().unwrap();
        scene.land_fit_for_tests(AlignOutcome::Candidates(candidate_result(Rigid::new(
            DQuat::IDENTITY,
            DVec3::X,
        ))));
        assert!(scene.alignment_measurement_ready());
        assert!(scene.tools.align.settings.show_deviation);
        match change {
            0 => scene.apply_align_mask_command(MaskCommand::FitNowhere),
            1 => {
                scene.nudge_align_layer(moving, Affine3A::from_translation(Vec3::Y));
                scene.forget_align_fit("manual pose changed");
            }
            2 => scene.apply_history_navigation_now(false, &egui::Context::default()),
            _ => scene.invalidate_alignment_for_visibility_changes(&[moving]),
        }
        assert!(scene.tools.align.fitted.is_none());
        assert!(!scene.tools.align.settings.show_deviation);
        scene.tools.align.tab = AlignTab::Automatically;
        scene.settle_align_tab_change();
        assert!(!scene.alignment_measurement_ready());
    }
}

#[test]
fn the_heatmap_does_not_survive_a_trip_to_adjust_pose() {
    let (mut app, _, _) = app_with_a_pair("heatmap-tab-round-trip");
    let mut scene = app.active_context().unwrap();
    scene.land_fit_for_tests(AlignOutcome::Candidates(candidate_result(Rigid::new(
        DQuat::IDENTITY,
        DVec3::X,
    ))));
    assert!(scene.alignment_measurement_ready());
    assert!(
        scene.align_worker_mut().is_busy() || scene.align_worker_mut().has_pending_output(),
        "the measurement that paints the heatmap is submitted with the fit"
    );
    for tab in [AlignTab::Manually, AlignTab::Automatically] {
        scene.tools.align.tab = tab;
        scene.settle_align_tab_change();
        assert!(!scene.alignment_measurement_ready());
        assert!(!scene.tools.align.settings.show_deviation);
        assert!(!scene.align_overlay_is_up());
    }
}

#[test]
fn hiding_the_heatmap_keeps_the_fit_it_describes() {
    let (mut app, _, _) = app_with_a_pair("heatmap-hide-keeps-fit");
    let mut scene = app.active_context().unwrap();
    scene.land_fit_for_tests(AlignOutcome::Candidates(candidate_result(Rigid::new(
        DQuat::IDENTITY,
        DVec3::X,
    ))));
    scene.hide_align_map();
    assert!(scene.alignment_measurement_ready());
    scene.tools.align.settings.show_deviation = true;
    scene.run_align_measure();
    assert!(scene.align_worker_mut().is_busy() || scene.align_worker_mut().has_pending_output());
}

#[test]
fn an_invalid_result_cannot_move_the_scan() {
    let (mut app, moving, _) = app_with_a_pair("invalid-fit-result");
    let mut result = candidate_result(Rigid::IDENTITY);
    result.candidates[0].pose.rotation = DQuat::from_xyzw(f64::NAN, 0., 0., 1.);
    let mut scene = app.active_context().unwrap();
    scene.land_fit_for_tests(AlignOutcome::Candidates(result));
    assert_eq!(scene.document.edit_mode.undo_len(), 0);
    assert!(scene.tools.align.fitted.is_none());

    scene.land_fit_for_tests(AlignOutcome::InvalidInput(AlignmentInputError::NonFinite {
        field: InputField::MovingPositions,
        index: 7,
    }));
    assert!(
        scene
            .tools
            .align
            .status
            .as_ref()
            .unwrap()
            .contains("MovingPositions")
    );

    scene.land_fit_for_tests(AlignOutcome::Failed {
        rejection: AlignFailure::Fit(FitRejection::TooFewPairs { have: 1, need: 2 }),
    });
    assert!(scene.tools.align.pending_fit.is_none());
    assert_eq!(layer_pose(&app, moving), Affine3A::IDENTITY);
    assert!(status_is(&app, message_id!("align-reject-toofew")));
}

/// A correction whose quaternion is not unit length must be refused before it moves the scan.
#[test]
fn a_scaled_correction_quaternion_cannot_move_the_scan() {
    let (mut app, moving, _) = app_with_a_pair("scaled-correction-refused");
    let mut scene = app.active_context().unwrap();
    let correction = Rigid {
        rotation: DQuat::from_xyzw(0., 0., 0., 2.),
        translation: DVec3::ZERO,
    };
    scene.land_fit_for_tests(AlignOutcome::Candidates(candidate_result(correction)));
    assert_eq!(scene.document.edit_mode.undo_len(), 0);
    assert!(scene.tools.align.fitted.is_none());
    assert_eq!(layer_pose(&app, moving), Affine3A::IDENTITY);
    assert!(status_is(&app, message_id!("align-reject-nonfinite")));
}

/// A search that did not complete, or produced only its unrefined start pose, must not land a fit.
#[test]
fn an_unfinished_search_cannot_land_a_fit() {
    for no_surface in [true, false] {
        let (mut app, moving, _) = app_with_a_pair("unfinished-search-refused");
        let mut result = candidate_result(Rigid::new(DQuat::IDENTITY, DVec3::X));
        let case = if no_surface {
            result.completion = Completion::NoUsableSurface;
            "no usable surface"
        } else {
            result.candidates[0].refinement = RefinementTermination::NotStarted;
            "unrefined start pose"
        };
        let mut scene = app.active_context().unwrap();
        scene.land_fit_for_tests(AlignOutcome::Candidates(result));

        assert_eq!(scene.document.edit_mode.undo_len(), 0, "{case}");
        assert!(scene.tools.align.fitted.is_none(), "{case}");
        assert!(scene.tools.align.pending_fit.is_none(), "{case}");
        assert_eq!(layer_pose(&app, moving), Affine3A::IDENTITY, "{case}");
        assert!(
            !status_is(&app, message_id!("align-status-refined")),
            "{case}"
        );
    }
}

/// A correction that leaves the pose where it is must not add a history step.
#[test]
fn a_correction_that_matches_the_pose_records_no_history() {
    let (mut app, moving, _) = app_with_a_pair("unchanged-correction");
    let before = layer_pose(&app, moving);
    let mut scene = app.active_context().unwrap();
    scene.tools.align.pending_fit = scene.current_fit_key();
    assert!(scene.apply_fit_correction(Rigid::IDENTITY));
    assert_eq!(scene.document.edit_mode.undo_len(), 0);
    assert_eq!(layer_pose(&app, moving), before);
}

/// A scene reset must not leave a fit key for a job it has just discarded.
#[test]
fn a_scene_reset_clears_the_pending_fit() {
    let (mut app, _, _) = app_with_a_pair("reset-clears-pending-fit");
    let mut scene = app.active_context().unwrap();
    scene.tools.align.pending_fit = scene.current_fit_key();
    assert!(scene.tools.align.pending_fit.is_some());
    scene.reset_align_state_for_scene_clear();
    assert!(scene.tools.align.pending_fit.is_none());
}

#[test]
fn resetting_the_align_state_discards_a_queued_completion() {
    let (mut app, _moving_id, _fixed_id) = app_with_a_landed_fit("align-reset-generation");
    let mut scene = app.active_context().expect("live test scene");
    scene.tools.align.pending_fit = scene.current_fit_key();
    let stale_generation = scene.align_worker_mut().generation();
    let worker = scene.align_worker_mut();
    worker.publish_for_tests(
        stale_generation,
        AlignOutcome::Candidates(candidate_result(Rigid::new(DQuat::IDENTITY, DVec3::X))),
    );

    scene.reset_align_state_for_scene_clear();
    assert_ne!(
        scene.align_worker_mut().generation(),
        stale_generation,
        "the reset must revoke the generation the completion was stamped with"
    );
    assert!(
        scene.align_worker_mut().drain().is_empty(),
        "a completion queued before the reset is discarded"
    );
    scene.drain_align_worker(&egui::Context::default());
    assert_eq!(
        scene.document.edit_mode.undo_len(),
        0,
        "the discarded completion must not become a history step"
    );
}

#[test]
fn best_fit_correction_clears_rejected_pairs() {
    let (mut app, _moving, _fixed) = app_with_a_pair("noop-best-fit-rejected");
    let mut scene = app.active_context().expect("live test scene");
    scene.tools.align.rejected = vec![0];
    scene.land_fit_for_tests(AlignOutcome::Candidates(candidate_result(Rigid::IDENTITY)));

    assert!(
        scene.tools.align.rejected.is_empty(),
        "a landed best fit replaces the last fit, so old outlier marks must go"
    );
}
