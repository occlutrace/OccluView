//! Align result application: worker completions, pose commits, and the claims a scene
//! change revokes.

use eframe::egui;
use glam::Affine3A;
use occluview_align::{
    AlignmentInputError, AlignmentSearchResult, DeviationStats, FitRejection, Observability,
};
use occluview_core::SceneMeshId;

use super::super::SceneContext;
use crate::align::state::AlignOverlay;
use super::pose_mutation::{stage_layer_pose, PoseMutation};
use crate::align::state::FittedAlignment;
use crate::align::worker::{AlignCompletion, AlignFailure, AlignOutcome, AlignWorker};
use crate::i18n::{message_id, MessageId};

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
    /// Drop the landed fit, shown map, and jobs when a visibility change touches the current pair.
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
                .tr(message_id!("align-status-visibility-changed"));
            self.invalidate_deviation_map(&reason);
        }
    }

    /// Drop the fit, rejected pairs, shown map, and jobs when a geometry change touches the pair.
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
                .tr(message_id!("align-status-scan-changed"));
            self.forget_align_fit(&reason);
        }
    }

    /// Apply the current generation's worker completions; a failed worker is dropped and reported.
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
            self.tools.align.rejected.clear();
            self.tools.align.settings.show_deviation = false;
            if self.tools.align.overlay == AlignOverlay::Map {
                self.clear_deviation_overlay();
            }
            self.tools.align.status = Some(
                self.ui
                    .locale
                    .tr(message_id!("align-status-worker-unavailable")),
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
                        .tr(message_id!("align-status-aligned-points")),
                );
                self.tools.align.rejected = rejected;
                self.tools.align.status = Some(
                    self.ui
                        .locale
                        .tr(message_id!("align-status-aligned")),
                );
            }
            AlignOutcome::Candidates(found) => self.apply_best_fit(&found),
            AlignOutcome::InvalidInput(error) => {
                self.tools.align.pending_fit = None;
                self.tools.align.fitted = None;
                let AlignmentInputError::NonFinite { field, index } = error;
                tracing::warn!(?field, index, "alignment input is non-finite");
                self.tools.align.status = Some(self.ui.locale.tr_with(
                    message_id!("align-input-nonfinite"),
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
                    // The map belongs to a measurement this refusal invalidated.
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

    fn apply_best_fit(&mut self, found: &AlignmentSearchResult) {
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
                .map(|key| FittedAlignment {
                    key,
                    confidence: best.confidence,
                });
        self.tools.align.status = Some(
            self.ui
                .locale
                .tr(message_id!("align-status-refined")),
        );
        if self.tools.contacts.is_open() {
            let ctx = self.ui.repaint_ctx.clone();
            self.close_contacts(&ctx);
        }
        self.tools.align.settings.show_deviation = true;
        self.measure_if_shown();
    }

    /// Adopt the measurement's scale and colors when the map is authorized and shown;
    /// a hidden or unauthorized result returns silently, a refused map sets its status.
    fn apply_measured_outcome(
        &mut self,
        colors: Vec<[u8; 4]>,
        stats: DeviationStats,
        seen: Option<Observability>,
        scale_mm: f64,
    ) {
        // A late result must not resurrect a hidden or unauthorized map.
        if !self.alignment_measurement_ready() || !self.tools.align.settings.show_deviation {
            return;
        }
        // The brush owns the per-vertex color channel while open.
        if self.tools.align.brush.is_armed() {
            self.tools.align.status = Some(
                self.ui
                    .locale
                    .tr(message_id!("align-status-measure-dropped")),
            );
            return;
        }
        self.tools.align.settings.scale_mm = scale_mm;
        let Some(_summary) = stats.summary else {
            self.tools.align.settings.show_deviation = false;
            self.clear_deviation_overlay();
            self.tools.align.status = Some(
                self.ui
                    .locale
                    .tr(message_id!("align-status-no-summary")),
            );
            return;
        };
        if seen.is_none() {
            self.tools.align.settings.show_deviation = false;
            self.clear_deviation_overlay();
            self.tools.align.status = Some(
                self.ui
                    .locale
                    .tr(message_id!("align-fail-unobservable")),
            );
            return;
        }
        if !self.apply_deviation_colors(colors) {
            // The colors must cover the live moving layer exactly; a mismatch leaves the map down.
            self.tools.align.fitted = None;
            self.tools.align.settings.show_deviation = false;
            self.clear_deviation_overlay();
            self.tools.align.status = Some(
                self.ui
                    .locale
                    .tr(message_id!("align-status-measure-unavailable")),
            );
            return;
        }
        self.tools.align.status = Some(
            self.ui
                .locale
                .tr(message_id!("align-status-measured")),
        );
    }

    /// Re-run the measurement when the brush is closed, the fit is authorized, the map
    /// is shown, and both roles are named.
    pub(super) fn measure_if_shown(&mut self) {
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

    /// Hide the heatmap, cancel running align jobs, and clear the overlay; the landed fit stays.
    pub(super) fn hide_align_map(&mut self) {
        self.tools.align.settings.show_deviation = false;
        self.abandon_align_jobs();
        self.clear_deviation_overlay();
    }

    /// Drop the landed fit, shown map, and jobs for `reason`; operator markings stay.
    pub(super) fn invalidate_deviation_map(&mut self, reason: &str) {
        // Cancel work for the previous pose before clearing its map.
        self.abandon_align_jobs();
        // The claim describes the same pose, so clear it even with no visible map.
        self.tools.align.fitted = None;
        self.tools.align.settings.show_deviation = false;
        if self.tools.align.overlay != AlignOverlay::Map {
            return;
        }
        self.clear_deviation_overlay();
        self.tools.align.status = Some(self.ui.locale.tr_with(
            message_id!("align-status-remeasure"),
            &[("reason", reason)],
        ));
    }

    /// Discard pending and finished align jobs without waiting on the worker.
    pub(super) fn abandon_align_jobs(&mut self) {
        self.tools.align.pending_fit = None;
        if let Some(worker) = self.tools.align.worker.as_ref() {
            worker.bump_generation();
        }
    }

    /// Commit an open drag and drop the fit, map, and jobs for a tab switch.
    pub(super) fn settle_align_tab_change(&mut self) {
        self.finish_align_drag();
        self.abandon_align_jobs();
        self.tools.align.fitted = None;
        self.tools.align.settings.show_deviation = false;
        // A partial update can leave a color cache or ghost alive.
        let had_derived_overlay = self.tools.align.overlay != AlignOverlay::Nothing
            || self.align_overlay_is_up()
            || !self.tools.align.ghosted.is_empty();
        if had_derived_overlay {
            self.clear_deviation_overlay();
            self.tools.align.status = Some(
                self.ui
                    .locale
                    .tr(message_id!("align-status-map-elsewhere")),
            );
        }
    }

    /// Commit the pose as one history step; true also when it already matches.
    /// False when the scene or moving layer is gone, or another edit owns history.
    pub(super) fn commit_align_affine(&mut self, pose: Affine3A) -> bool {
        let Some(scene) = self.document.scene.clone() else {
            return false;
        };
        let Some(moving_id) = self.tools.align.tool.moving_layer() else {
            return false;
        };
        let next = match stage_layer_pose(
            scene.as_ref(),
            &mut self.document.edit_mode,
            moving_id,
            pose,
        ) {
            PoseMutation::Refused => return false,
            PoseMutation::Unchanged => return true,
            PoseMutation::Changed(next) => next,
        };
        self.set_scene(next, false);
        // An aligned scan is unsaved work; the close guard reads this flag.
        self.document.mark_mesh_edits_unsaved(moving_id);
        true
    }

    /// Clear rejected pairs and drop the landed fit and map for `reason`.
    pub(in crate::app) fn forget_align_fit(&mut self, reason: &str) {
        self.tools.align.rejected.clear();
        self.invalidate_deviation_map(reason);
    }
}

/// Catalog key and placeholder values for a typed align failure.
fn align_failure_parts(failure: AlignFailure) -> (MessageId, String, String) {
    match failure {
        AlignFailure::Fit(rejection) => fit_rejection_parts(rejection),
        AlignFailure::FixedSurfaceMissing => (
            message_id!("align-fail-no-surface-fixed"),
            String::new(),
            String::new(),
        ),
        AlignFailure::MovingSurfaceMissing => (
            message_id!("align-fail-no-surface-moving"),
            String::new(),
            String::new(),
        ),
        AlignFailure::MeasurementUnavailable => (
            message_id!("align-fail-recolor"),
            String::new(),
            String::new(),
        ),
        AlignFailure::MeasurementUnobservable => (
            message_id!("align-fail-unobservable"),
            String::new(),
            String::new(),
        ),
    }
}

fn fit_rejection_parts(rejection: FitRejection) -> (MessageId, String, String) {
    let key = match rejection {
        FitRejection::TooManyPairs { .. } => {
            message_id!("align-reject-toomany")
        }
        FitRejection::TooFewPairs { .. } => message_id!("align-reject-toofew"),
        FitRejection::Unpaired { .. } => message_id!("align-reject-unpaired"),
        FitRejection::Degenerate { .. } => {
            message_id!("align-reject-degenerate-plain")
        }
        FitRejection::UnitMismatch { .. } => message_id!("align-reject-unit"),
        FitRejection::Apart { .. } => message_id!("align-reject-apart"),
        FitRejection::NonFinite => message_id!("align-reject-nonfinite"),
        FitRejection::Inconsistent { .. } => {
            message_id!("align-reject-inconsistent")
        }
    };
    (key, String::new(), String::new())
}

#[cfg(test)]
#[path = "authority_tests.rs"]
mod authority_tests;

#[cfg(test)]
#[path = "pose_tests.rs"]
mod pose_tests;

#[cfg(test)]
#[path = "results_tests.rs"]
mod results_tests;

#[cfg(test)]
#[path = "outcome_tests.rs"]
mod outcome_tests;
