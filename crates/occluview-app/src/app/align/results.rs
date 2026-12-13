//! Applying align-worker results, and invalidating them when the input scene changes.

use eframe::egui;
use occluview_align::FitRejection;
#[cfg(test)]
use occluview_align::Rigid;
use occluview_core::SceneMeshId;

use super::super::SceneContext;
use super::display::AlignOverlay;
use crate::align::align_worker::{AlignCompletion, AlignFailure, AlignOutcome, AlignWorker};

fn change_affects_pair(
    moving: Option<SceneMeshId>,
    fixed: Option<SceneMeshId>,
    changed_layers: &[SceneMeshId],
) -> bool {
    [moving, fixed]
        .into_iter()
        .flatten()
        .any(|layer| changed_layers.contains(&layer))
}

impl SceneContext<'_> {
    /// Invalidate the fit when a selected surface changes visibility.
    pub(in crate::app) fn invalidate_alignment_for_visibility_changes(
        &mut self,
        changed_layers: &[SceneMeshId],
    ) {
        if change_affects_pair(
            self.tools.align.tool.moving_layer(),
            self.tools.align.tool.fixed_layer(),
            changed_layers,
        ) {
            let reason = self
                .ui
                .locale
                .tr(crate::i18n::message_id!("align-status-visibility-changed"));
            self.invalidate_deviation_map(&reason);
        }
    }

    /// Invalidate the fit when a selected layer's mesh is replaced in place.
    pub(in crate::app) fn invalidate_alignment_for_geometry_changes(
        &mut self,
        changed_layers: &[SceneMeshId],
    ) {
        if change_affects_pair(
            self.tools.align.tool.moving_layer(),
            self.tools.align.tool.fixed_layer(),
            changed_layers,
        ) {
            let reason = self
                .ui
                .locale
                .tr(crate::i18n::message_id!("align-status-scan-changed"));
            self.forget_align_fit(&reason);
        }
    }

    /// Drain finished jobs and apply them.
    pub(in crate::app) fn drain_align_worker(&mut self, ctx: &egui::Context) {
        let worker_failed = self
            .tools
            .align
            .worker
            .as_ref()
            .is_some_and(AlignWorker::has_failed);
        if worker_failed {
            // A failed worker ends the fit; operator markings stay.
            self.tools.align.fitted = None;
            self.tools.align.pending_fit = None;
            self.tools.align.settings.show_deviation = false;
            if self.tools.align.overlay == AlignOverlay::Map {
                self.clear_deviation_overlay();
            }
            self.tools.align.status = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("align-status-worker-unavailable")),
            );
            // Drop the stopped worker so the next job can spawn a fresh one.
            self.tools.align.worker = None;
            ctx.request_repaint();
            return;
        }
        let Some(worker) = self.tools.align.worker.as_ref() else {
            return;
        };
        let completions: Vec<AlignCompletion> = worker.drain();
        if completions.is_empty() {
            return;
        }
        for completion in completions {
            // Re-read the generation: applying one result can invalidate the rest.
            let current = self
                .tools
                .align
                .worker
                .as_ref()
                .map_or(completion.generation, AlignWorker::generation);
            if completion.generation != current {
                continue;
            }
            self.apply_align_outcome(completion, ctx);
        }
        ctx.request_repaint();
    }

    /// Apply one finished job.
    fn apply_align_outcome(&mut self, completion: AlignCompletion, ctx: &egui::Context) {
        match completion.outcome {
            AlignOutcome::Aligned {
                correction,
                rejected,
            } => {
                if !self.apply_fit_correction(correction) {
                    return;
                }
                // A point fit drops the previous map; best-fit matching measures next.
                self.forget_align_fit(
                    &self
                        .ui
                        .locale
                        .tr(crate::i18n::message_id!("align-status-aligned-points")),
                );
                self.tools.align.rejected = rejected;
                self.tools.align.status = Some(
                    self.ui
                        .locale
                        .tr(crate::i18n::message_id!("align-status-aligned")),
                );
            }
            AlignOutcome::Candidates(found) => self.apply_best_fit(&found),
            AlignOutcome::InvalidInput(error) => {
                self.tools.align.pending_fit = None;
                self.tools.align.fitted = None;
                let occluview_align::AlignmentInputError::NonFinite { field, index } = error;
                tracing::warn!(?field, index, "alignment input is non-finite");
                self.tools.align.status = Some(self.ui.locale.tr_with(
                    crate::i18n::message_id!("align-input-nonfinite"),
                    &[
                        ("field", format!("{field:?}").as_str()),
                        ("index", index.to_string().as_str()),
                    ],
                ));
            }
            AlignOutcome::Measured {
                colors,
                stats,
                seen,
                scale_mm,
            } => {
                self.apply_measured_outcome(colors, stats, seen, scale_mm);
            }
            AlignOutcome::Failed { rejection } => {
                self.tools.align.pending_fit = None;
                if matches!(rejection, AlignFailure::MeasurementUnobservable) {
                    // The map belongs to a measurement this refusal has
                    // invalidated.
                    self.tools.align.settings.show_deviation = false;
                    self.clear_deviation_overlay();
                }
                let (key, a, b) = align_failure_parts(rejection);
                self.tools.align.status = Some(
                    self.ui
                        .locale
                        .tr_with(key, &[("a", a.as_str()), ("b", b.as_str())]),
                );
            }
        }
        ctx.request_repaint();
    }

    /// Seat the moving scan in the first candidate pose and show the fit.
    fn apply_best_fit(&mut self, found: &occluview_align::AlignmentSearchResult) {
        let Some(best) = found.candidates.first() else {
            self.tools.align.pending_fit = None;
            return;
        };
        if !self.apply_fit_correction(best.pose) {
            return;
        }
        // The commit drops derived claims, so record the fit against the landed pose.
        self.tools.align.fitted =
            self.current_fit_key()
                .map(|key| crate::align::align_state::FittedAlignment {
                    key,
                    confidence: best.confidence,
                });
        self.tools.align.status = Some(
            self.ui
                .locale
                .tr(crate::i18n::message_id!("align-status-refined")),
        );
        // A landed fit closes the open contact reading before its own map goes up.
        if self.tools.contacts.is_open() {
            let ctx = self.ui.repaint_ctx.clone();
            self.close_contacts(&ctx);
        }
        self.tools.align.settings.show_deviation = true;
        self.measure_if_shown();
    }

    /// Adopt the measurement's scale, paint its colours, and report the summary.
    fn apply_measured_outcome(
        &mut self,
        colors: Vec<[u8; 4]>,
        stats: occluview_align::DeviationStats,
        seen: Option<occluview_align::Observability>,
        scale_mm: f64,
    ) {
        // A late result must not resurrect a hidden or unauthorized map.
        if !self.alignment_measurement_ready() || !self.tools.align.settings.show_deviation {
            return;
        }
        // The brush owns the per-vertex colour channel while open.
        if self.tools.align.brush.is_armed() {
            self.tools.align.status = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("align-status-measure-dropped")),
            );
            return;
        }
        // The legend must show the scale used for colouring.
        self.tools.align.settings.scale_mm = scale_mm;
        let Some(_summary) = stats.summary else {
            self.tools.align.settings.show_deviation = false;
            self.clear_deviation_overlay();
            self.tools.align.deviation_stats = Some(stats);
            self.tools.align.status = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("align-status-no-summary")),
            );
            return;
        };
        // Presentation-side guard: clear any previous map before returning.
        if seen.is_none() {
            self.tools.align.settings.show_deviation = false;
            self.clear_deviation_overlay();
            self.tools.align.status = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("align-fail-unobservable")),
            );
            return;
        }
        self.tools.align.deviation_stats = Some(stats);
        if !self.apply_deviation_colors(colors) {
            // The layer can vanish between the worker snapshot and this poll.
            self.tools.align.fitted = None;
            self.tools.align.settings.show_deviation = false;
            self.clear_deviation_overlay();
            self.tools.align.status = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("align-status-measure-unavailable")),
            );
            return;
        }
        self.tools.align.status = Some(
            self.ui
                .locale
                .tr(crate::i18n::message_id!("align-status-measured")),
        );
    }

    /// Measure again after a pose change, but only if the map is on screen.
    pub(in crate::app) fn measure_if_shown(&mut self) {
        // Not while the brush is open: the markings and the map share the
        // layer's per-vertex colours.
        if self.tools.align.brush.is_armed() {
            return;
        }
        if self.alignment_measurement_ready()
            && self.tools.align.settings.show_deviation
            && self.tools.align.tool.can_measure()
        {
            self.run_align_measure();
        }
    }

    /// Drop the map and any jobs for the pose it described.
    pub(in crate::app) fn invalidate_deviation_map(&mut self, reason: &str) {
        // Cancel work for the previous pose before clearing its map.
        self.abandon_align_jobs();
        // The claim describes the same pose, so clear it even with no visible map.
        self.tools.align.fitted = None;
        self.tools.align.settings.show_deviation = false;
        // Preserve operator markings; only the derived map is stale.
        if self.tools.align.overlay != AlignOverlay::Map {
            return;
        }
        self.clear_deviation_overlay();
        self.tools.align.status = Some(self.ui.locale.tr_with(
            crate::i18n::message_id!("align-status-remeasure"),
            &[("reason", reason)],
        ));
    }

    /// Discard pending and finished align jobs without waiting on the worker.
    pub(in crate::app) fn abandon_align_jobs(&mut self) {
        self.tools.align.pending_fit = None;
        if let Some(worker) = self.tools.align.worker.as_ref() {
            worker.bump_generation();
        }
    }

    /// Commit the open drag, revoke the fit, and clear tab-owned overlays.
    pub(in crate::app) fn settle_align_tab_change(&mut self) {
        // Commit any open drag before changing which tab owns pointer input.
        self.finish_align_drag();
        self.abandon_align_drag();
        self.abandon_align_jobs();
        self.tools.align.fitted = None;
        self.tools.align.settings.show_deviation = false;
        // A partial update can leave a colour cache or ghost alive.
        let had_derived_overlay = self.tools.align.overlay != AlignOverlay::Nothing
            || self.align_overlay_is_up()
            || !self.tools.align.ghosted.is_empty();
        if had_derived_overlay {
            self.clear_deviation_overlay();
        }
        if had_derived_overlay {
            self.tools.align.status = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("align-status-map-elsewhere")),
            );
        }
    }

    /// Commit the pose as one undo step; false if the layer left or history is busy.
    pub(in crate::app) fn commit_align_affine(&mut self, pose: glam::Affine3A) -> bool {
        let Some(scene) = self.document.scene.clone() else {
            return false;
        };
        let Some(moving_id) = self.tools.align.tool.moving_layer() else {
            return false;
        };
        let next = match super::mutation::stage_layer_pose(
            scene.as_ref(),
            &mut self.document.edit_mode,
            moving_id,
            pose,
        ) {
            super::mutation::PoseMutation::Refused => return false,
            super::mutation::PoseMutation::Unchanged => return true,
            super::mutation::PoseMutation::Changed(next) => next,
        };
        self.set_scene(next, false);
        // An aligned scan is unsaved work; the close guard reads this flag.
        self.document.mark_mesh_edits_unsaved(moving_id);
        true
    }

    #[cfg(test)]
    fn commit_align_pose(&mut self, pose: Rigid) -> bool {
        self.commit_align_affine(pose.to_affine())
    }

    /// Forget the fit: outlier marks, map, and in-flight jobs.
    /// Rejected marks index pairs by position, so they cannot outlive the fit.
    pub(in crate::app) fn forget_align_fit(&mut self, reason: &str) {
        self.tools.align.rejected.clear();
        self.invalidate_deviation_map(reason);
    }
}

/// Catalog key and placeholder values for a typed align failure.
fn align_failure_parts(failure: AlignFailure) -> (crate::i18n::MessageId, String, String) {
    match failure {
        AlignFailure::Fit(rejection) => fit_rejection_parts(rejection),
        AlignFailure::FixedSurfaceMissing => (
            crate::i18n::message_id!("align-fail-no-surface-fixed"),
            String::new(),
            String::new(),
        ),
        AlignFailure::MovingSurfaceMissing => (
            crate::i18n::message_id!("align-fail-no-surface-moving"),
            String::new(),
            String::new(),
        ),
        AlignFailure::MeasurementUnavailable => (
            crate::i18n::message_id!("align-fail-recolor"),
            String::new(),
            String::new(),
        ),
        AlignFailure::MeasurementUnobservable => (
            crate::i18n::message_id!("align-fail-unobservable"),
            String::new(),
            String::new(),
        ),
    }
}

fn fit_rejection_parts(rejection: FitRejection) -> (crate::i18n::MessageId, String, String) {
    let key = match rejection {
        FitRejection::TooManyPairs { .. } => {
            crate::i18n::message_id!("align-reject-toomany")
        }
        FitRejection::TooFewPairs { .. } => crate::i18n::message_id!("align-reject-toofew"),
        FitRejection::Unpaired { .. } => crate::i18n::message_id!("align-reject-unpaired"),
        FitRejection::Degenerate { .. } => {
            crate::i18n::message_id!("align-reject-degenerate-plain")
        }
        FitRejection::UnitMismatch { .. } => crate::i18n::message_id!("align-reject-unit"),
        FitRejection::Apart { .. } => crate::i18n::message_id!("align-reject-apart"),
        FitRejection::NonFinite => crate::i18n::message_id!("align-reject-nonfinite"),
        FitRejection::Inconsistent { .. } => {
            crate::i18n::message_id!("align-reject-inconsistent")
        }
    };
    (key, String::new(), String::new())
}

impl SceneContext<'_> {
    /// The align worker, respawned when its thread has failed; a failed worker
    /// refuses every job.
    pub(in crate::app) fn align_worker_mut(&mut self) -> &mut AlignWorker {
        if self
            .tools
            .align
            .worker
            .as_ref()
            .is_some_and(AlignWorker::has_failed)
        {
            // Dropping it stops the thread and clears its queue.
            self.tools.align.worker = None;
        }
        let repaint_ctx = self.ui.repaint_ctx.clone();
        self.tools
            .align
            .worker
            .get_or_insert_with(|| AlignWorker::spawn_with_repaint(repaint_ctx))
    }
}

#[cfg(test)]
#[path = "authority_tests.rs"]
mod authority_tests;

#[cfg(test)]
#[path = "session_tests.rs"]
mod session_tests;

#[cfg(test)]
#[path = "pose_tests.rs"]
mod pose_tests;

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::Rigid;

    /// Each typed failure resolves to its intended catalog key.
    #[test]
    fn typed_failures_resolve_to_their_catalog_keys() {
        let cases = [
            (
                super::AlignFailure::FixedSurfaceMissing,
                "align-fail-no-surface-fixed",
            ),
            (
                super::AlignFailure::MeasurementUnavailable,
                "align-fail-recolor",
            ),
            (
                super::AlignFailure::MeasurementUnobservable,
                "align-fail-unobservable",
            ),
            (
                super::AlignFailure::MovingSurfaceMissing,
                "align-fail-no-surface-moving",
            ),
            (
                super::AlignFailure::Fit(occluview_align::FitRejection::NonFinite),
                "align-reject-nonfinite",
            ),
        ];
        for (failure, key) in cases {
            assert_eq!(super::align_failure_parts(failure).0.as_str(), key);
        }
        for (reason, key) in [
            (
                occluview_align::FitRejection::TooManyPairs {
                    have: 129,
                    max: occluview_align::MAX_PAIRS,
                },
                "align-reject-toomany",
            ),
            (
                occluview_align::FitRejection::TooFewPairs { have: 2, need: 3 },
                "align-reject-toofew",
            ),
            (
                occluview_align::FitRejection::Unpaired {
                    moving: 4,
                    fixed: 5,
                },
                "align-reject-unpaired",
            ),
            (
                occluview_align::FitRejection::Degenerate {
                    weak_axes: [false; 3],
                },
                "align-reject-degenerate-plain",
            ),
            (
                occluview_align::FitRejection::Degenerate {
                    weak_axes: [true, false, true],
                },
                "align-reject-degenerate-plain",
            ),
            (
                occluview_align::FitRejection::UnitMismatch { ratio: 2.5 },
                "align-reject-unit",
            ),
            (
                occluview_align::FitRejection::Apart {
                    separation: 12.0,
                    allowed: 3.0,
                },
                "align-reject-apart",
            ),
            (
                occluview_align::FitRejection::NonFinite,
                "align-reject-nonfinite",
            ),
        ] {
            assert_eq!(super::fit_rejection_parts(reason).0.as_str(), key);
        }
    }

    #[test]
    fn a_committed_pose_is_applied_undoable_and_unsaved_work() {
        use crate::app::app_test_support::{named_scene, push_named_layer, test_app};
        use glam::Affine3A;

        let mut app = test_app("commit-align-pose");
        let mut scene = named_scene("lower", 0.0);
        let moving_id = push_named_layer(&mut scene, "upper", 5.0);
        app.workspace.scenes[0].document.scene = Some(std::sync::Arc::new(scene));
        app.workspace.scenes[0].tools.align.tool.arm();
        app.workspace.scenes[0]
            .tools
            .align
            .tool
            .imply_pair(&[moving_id, moving_id]);

        let pose = Rigid::new(glam::DQuat::IDENTITY, glam::DVec3::new(1.5, -2.0, 0.25));
        assert!(
            app.active_context()
                .expect("live test scene")
                .commit_align_pose(pose),
            "a fit on a live scene commits"
        );

        let moved = app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()[1]
            .transform;
        assert_eq!(moved, pose.to_affine(), "the pose reaches the live scene");
        assert!(
            app.workspace.scenes[0].document.has_unsaved_mesh_edits(),
            "the close guard must see the alignment, or it is lost without asking"
        );

        app.active_context()
            .expect("live test scene")
            .apply_history_navigation_now(false, &egui::Context::default());
        assert_eq!(
            app.workspace.scenes[0]
                .document
                .scene
                .as_ref()
                .expect("scene")
                .meshes()[1]
                .transform,
            Affine3A::IDENTITY,
            "Ctrl+Z returns the scan to where it was"
        );
    }

    #[test]
    fn change_invalidation_is_scoped_to_the_selected_pair() {
        use super::change_affects_pair;
        use occluview_core::{Mesh, SceneMesh};

        let moving = SceneMesh::new(Mesh::empty()).id();
        let fixed = SceneMesh::new(Mesh::empty()).id();
        let unrelated = SceneMesh::new(Mesh::empty()).id();

        assert!(change_affects_pair(Some(moving), Some(fixed), &[moving]));
        assert!(change_affects_pair(Some(moving), Some(fixed), &[fixed]));
        assert!(!change_affects_pair(
            Some(moving),
            Some(fixed),
            &[unrelated]
        ));
        assert!(!change_affects_pair(None, None, &[]));
    }
}

#[cfg(test)]
#[path = "fit_tests.rs"]
pub(in crate::app) mod fit_tests;
