//! Align result application: worker completions, pose commits, and claim revocation.

use eframe::egui;
use glam::Affine3A;
use occluview_align::{
    AlignmentInputError, AlignmentSearchResult, Completion, DeviationStats, FitRejection,
    InputCheck, Observability, RefinementTermination,
};
use occluview_core::SceneMeshId;

use super::super::SceneContext;
use super::pose_mutation::{PoseMutation, stage_layer_pose};
use crate::align::panel::AlignTab;
use crate::align::state::{AlignOverlay, FittedAlignment};
use crate::align::worker::{AlignCompletion, AlignFailure, AlignOutcome, AlignWorker};
use crate::i18n::{MessageId, message_id};
use crate::ui::palette::RGBA_CHANNELS;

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
            let reason = self.ui.locale.tr(message_id!("align-status-scan-changed"));
            self.forget_align_fit(&reason);
        }
        for &layer in changed_layers {
            if self
                .tools
                .align
                .overlay_colors
                .iter()
                .any(|(overlaid, _)| *overlaid == layer)
            {
                self.detach_overlay(layer);
            }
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
            self.tools.align.fitted = None;
            self.tools.align.pending_fit = None;
            self.tools.align.rejected.clear();
            self.tools.align.settings.show_deviation = false;
            if self.tools.align.overlay == AlignOverlay::Map {
                self.clear_align_overlay();
            }
            self.tools.align.status = Some(
                self.ui
                    .locale
                    .tr(message_id!("align-status-worker-unavailable")),
            );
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
                self.forget_align_fit(
                    &self
                        .ui
                        .locale
                        .tr(message_id!("align-status-aligned-points")),
                );
                self.tools.align.rejected = rejected;
                self.tools.align.seated_pairs = Some(self.tools.align.tool.pairs().len());
                self.tools.align.status =
                    Some(self.ui.locale.tr(message_id!("align-status-aligned")));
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
                    self.tools.align.settings.show_deviation = false;
                    self.clear_align_overlay();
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
        if found.input_check != InputCheck::Complete {
            self.tools.align.pending_fit = None;
            self.tools.align.status =
                Some(self.ui.locale.tr(message_id!("align-fail-unvalidated")));
            return;
        }
        // A search stopped by its deadline still holds its best seated pose; running it again
        // would stop at the same place.
        let ended = matches!(
            found.completion,
            Completion::Complete | Completion::Deadline
        );
        let seated = found
            .candidates
            .first()
            .filter(|best| ended && best.refinement != RefinementTermination::NotStarted);
        let Some(best) = seated else {
            self.tools.align.pending_fit = None;
            let key = match found.completion {
                Completion::Complete | Completion::NoUsableSurface => {
                    message_id!("align-status-no-summary")
                }
                Completion::Deadline | Completion::Cancelled | Completion::ResourceLimit => {
                    message_id!("align-fail-incomplete")
                }
            };
            self.tools.align.status = Some(self.ui.locale.tr(key));
            return;
        };
        if !self.apply_fit_correction(best.pose) {
            return;
        }
        // A surface fit uses no clicked pairs, so the last fit's outliers are stale.
        self.tools.align.rejected.clear();
        self.tools.align.fitted = self.current_fit_key().map(|key| FittedAlignment {
            key,
            confidence: best.confidence,
        });
        self.tools.align.status = Some(self.ui.locale.tr(message_id!("align-status-refined")));
        if self.tools.contacts.is_open() {
            let ctx = self.ui.repaint_ctx.clone();
            self.close_contacts(&ctx);
        }
        self.tools.align.settings.show_deviation = true;
        self.measure_if_shown();
    }

    /// Adopt the measurement's scale and colors when the map is authorized and shown.
    fn apply_measured_outcome(
        &mut self,
        colors: Vec<[u8; RGBA_CHANNELS]>,
        stats: DeviationStats,
        seen: Option<Observability>,
        scale_mm: f64,
    ) {
        if !self.alignment_measurement_ready() || !self.tools.align.settings.show_deviation {
            return;
        }
        if self.tools.align.brush.is_armed() {
            self.tools.align.status = Some(
                self.ui
                    .locale
                    .tr(message_id!("align-status-measure-dropped")),
            );
            return;
        }
        let Some(_summary) = stats.summary else {
            self.tools.align.settings.show_deviation = false;
            self.clear_align_overlay();
            self.tools.align.status =
                Some(self.ui.locale.tr(message_id!("align-status-no-summary")));
            return;
        };
        if seen.is_none() {
            self.tools.align.settings.show_deviation = false;
            self.clear_align_overlay();
            self.tools.align.status =
                Some(self.ui.locale.tr(message_id!("align-fail-unobservable")));
            return;
        }
        if !self.apply_deviation_colors(colors) {
            self.tools.align.fitted = None;
            self.tools.align.settings.show_deviation = false;
            self.clear_align_overlay();
            self.tools.align.status = Some(
                self.ui
                    .locale
                    .tr(message_id!("align-status-measure-unavailable")),
            );
            return;
        }
        self.tools.align.settings.scale_mm = scale_mm;
        self.tools.align.status = Some(self.ui.locale.tr(message_id!("align-status-measured")));
    }

    /// Re-run the measurement when the Automatic tab is open, the brush is closed, the
    /// fit authorized, the map shown, and both roles named.
    pub(super) fn measure_if_shown(&mut self) {
        if self.tools.align.tab != AlignTab::Automatically || self.tools.align.brush.is_armed() {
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
        self.clear_align_overlay();
    }

    /// Drop the landed fit, shown map, and jobs for `reason`; operator markings stay.
    pub(super) fn invalidate_deviation_map(&mut self, reason: &str) {
        self.abandon_align_jobs();
        self.tools.align.fitted = None;
        self.tools.align.settings.show_deviation = false;
        if self.tools.align.overlay != AlignOverlay::Map {
            return;
        }
        self.clear_align_overlay();
        self.tools.align.status = Some(
            self.ui
                .locale
                .tr_with(message_id!("align-status-remeasure"), &[("reason", reason)]),
        );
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
        self.tools.align.seated_pairs = None;
        self.tools.align.settings.show_deviation = false;
        let had_derived_overlay = self.tools.align.overlay != AlignOverlay::Nothing
            || self.align_overlay_is_up()
            || !self.tools.align.ghosted.is_empty();
        if had_derived_overlay {
            self.clear_align_overlay();
            self.tools.align.status =
                Some(self.ui.locale.tr(message_id!("align-status-map-elsewhere")));
        }
    }

    /// Commit the pose as one history step; false when the scene or moving layer is
    /// gone or history is owned.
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
        self.set_posed_scene(next);
        self.document.mark_mesh_edits_unsaved(moving_id);
        true
    }

    /// Clear rejected pairs and drop the landed fit and map for `reason`.
    pub(in crate::app) fn forget_align_fit(&mut self, reason: &str) {
        self.tools.align.rejected.clear();
        self.tools.align.seated_pairs = None;
        self.invalidate_deviation_map(reason);
    }
}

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
mod tests;
