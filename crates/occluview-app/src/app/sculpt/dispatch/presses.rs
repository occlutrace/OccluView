//! Queued sculpt presses: endpoint tracking and the start of a press once a worker is quiescent.

use std::collections::VecDeque;
use std::sync::Arc;

use eframe::egui;

use crate::app::SceneContext;
use crate::sculpt::kernel::BrushRayStep;
use crate::sculpt::tool::{PendingSculptPress, RetainedSculptSample, StrokeState};

use super::super::input::{
    SculptFrameState, SculptRaySample, SculptSampleAdmission, SculptTargetRaySample,
    pointer_changed,
};

/// The most passed positions a waiting press keeps.
const MAX_PENDING_TRAVEL: usize = 4096;

impl SceneContext<'_> {
    pub(super) fn update_pending_pointer(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
        frame: SculptFrameState,
    ) {
        if frame.down && frame.viewport_pointer.is_none() {
            self.break_path();
        }

        // Only the endpoint follows camera and brush changes; the press ray is fixed.
        let Some(index) = self.latest_unreleased_press() else {
            return;
        };
        let Some(point) = frame.viewport_pointer else {
            if !frame.down
                && let Some(pending) = self.tools.sculpt.pending_presses.get_mut(index)
            {
                pending.released = true;
            }
            return;
        };
        let sample = SculptRaySample::new(response.rect, point, frame.kind, frame.modifiers, false);
        self.update_pending_endpoint(ctx, sample, index);
        if !frame.down
            && let Some(pending) = self.tools.sculpt.pending_presses.get_mut(index)
        {
            pending.released = true;
        }
    }

    pub(super) fn update_pending_endpoint(
        &mut self,
        ctx: &egui::Context,
        sample: SculptRaySample,
        index: usize,
    ) {
        let update = self.pending_press_step(ctx, sample, index);
        if let (Some(step), Some(pending)) =
            (update, self.tools.sculpt.pending_presses.get_mut(index))
        {
            record_press_endpoint(pending, sample.pointer, step);
        }
    }

    pub(super) fn process_next_pending_press(&mut self, ctx: &egui::Context) -> bool {
        let Some(pending) = self.tools.sculpt.pending_presses.pop_front() else {
            return false;
        };
        self.start_pending_press(ctx, pending);
        true
    }

    fn start_pending_press(&mut self, ctx: &egui::Context, pending: PendingSculptPress) {
        let Some(scene) = self.document.scene.as_ref() else {
            self.tools.sculpt.pending_presses.clear();
            return;
        };
        let Some((index, entry)) = scene
            .meshes()
            .iter()
            .enumerate()
            .find(|(_, entry)| entry.id() == pending.layer_id && entry.visible)
        else {
            self.tools.sculpt.pending_presses.clear();
            return;
        };
        if self.sculpt_target_layer_id(scene) != Some(pending.layer_id)
            || entry.mesh.topology_id() != pending.topology_id
            || entry.transform.inverse() != pending.world_to_local
        {
            self.tools.sculpt.pending_presses.clear();
            return;
        }
        if self.tools.sculpt.pending_history.is_some() {
            self.tools.sculpt.pending_presses.push_front(pending);
            ctx.request_repaint();
            return;
        }

        let scene = Arc::clone(scene);
        let session_ready = self.ensure_sculpt_session_for_layer(&scene, index, pending.layer_id);
        let worker_ready = self.tools.sculpt.worker.as_ref().is_some_and(|worker| {
            worker.layer_id == pending.layer_id
                && worker.topology_id == pending.topology_id
                && worker.world_to_local == pending.world_to_local
                && worker.is_quiescent()
        });
        if !session_ready || !worker_ready {
            let can_still_prepare = self
                .tools
                .sculpt
                .pending_matches(pending.layer_id, pending.topology_id)
                || self.tools.sculpt.preparation_in_progress()
                || self.tools.sculpt.worker_has_pending_work();
            if !session_ready && !can_still_prepare {
                self.tools.sculpt.pending_presses.clear();
                self.scene_ui.status_message = Some(
                    self.ui
                        .locale
                        .tr(crate::i18n::message_id!("sculpt-worker-unavailable")),
                );
                return;
            }
            self.tools.sculpt.pending_presses.push_front(pending);
            if self.tools.sculpt.worker.is_none() {
                self.scene_ui.status_message = Some(
                    self.ui
                        .locale
                        .tr(crate::i18n::message_id!("sculpt-preparing")),
                );
            }
            ctx.request_repaint();
            return;
        }

        self.submit_pending_start(ctx, pending);
    }

    fn submit_pending_start(&mut self, ctx: &egui::Context, mut pending: PendingSculptPress) {
        let start_step = pending.start_step.clone();
        let accepted = self
            .tools
            .sculpt
            .worker
            .as_ref()
            .is_some_and(|worker| worker.try_apply_ray_step(start_step.clone()));
        if !accepted {
            self.tools.sculpt.pending_presses.push_front(pending);
            ctx.request_repaint();
            return;
        }
        self.tools.sculpt.stroke = Some(StrokeState {
            layer_id: pending.layer_id,
            last_pointer: pending.press_pointer,
            input_pointer: pending.press_pointer,
            last_ray: Some(start_step),
            hold_seconds: 0.0,
            path_break_pending: !pending.moved && !pending.released && pending.break_after_latest,
            release_pending: false,
            retained_samples: VecDeque::new(),
        });
        self.document.mark_unsaved_sculpt_stroke();

        let endpoint_accepted = if pending.moved {
            for passed in std::mem::take(&mut pending.travel) {
                if let Some(stroke) = self.tools.sculpt.stroke.as_mut() {
                    stroke.path_break_pending |= passed.break_before;
                }
                if self.submit_retained_sculpt_sample(passed.step, passed.pointer)
                    == SculptSampleAdmission::Overflow
                {
                    return;
                }
            }
            if let Some(stroke) = self.tools.sculpt.stroke.as_mut() {
                stroke.path_break_pending |= pending.break_before_latest;
            }
            let accepted = self
                .submit_retained_sculpt_sample(pending.latest_step.clone(), pending.latest_pointer)
                != SculptSampleAdmission::Overflow;
            if let Some(stroke) = self.tools.sculpt.stroke.as_mut() {
                stroke.release_pending = pending.released && !accepted;
                stroke.path_break_pending |= !pending.released && pending.break_after_latest;
            }
            accepted
        } else {
            true
        };
        if pending.released && endpoint_accepted {
            // The commit result controls only the next frame's finish retry.
            let _ = self.commit_sculpt_stroke(ctx);
        }
        self.render.invalidation.request_redraw();
        ctx.request_repaint();
    }

    pub(super) fn latest_unreleased_press(&self) -> Option<usize> {
        self.tools
            .sculpt
            .pending_presses
            .iter()
            .rposition(|pending| !pending.released)
    }

    fn pending_press_step(
        &self,
        ctx: &egui::Context,
        sample: SculptRaySample,
        index: usize,
    ) -> Option<BrushRayStep> {
        let pending = self.tools.sculpt.pending_presses.get(index)?;
        // A still pointer keeps its endpoint under the current camera and brush.
        if !pending.moved
            && !pointer_changed(pending.latest_pointer, [sample.pointer.x, sample.pointer.y])
        {
            return None;
        }
        let (world_to_local, local_per_world) = (pending.world_to_local, pending.local_per_world);
        self.sculpt_pending_ray_step(
            ctx,
            SculptTargetRaySample {
                sample,
                world_to_local,
                local_per_world,
            },
        )
    }
}

fn record_press_endpoint(pending: &mut PendingSculptPress, point: egui::Pos2, step: BrushRayStep) {
    if pointer_changed(pending.latest_pointer, [point.x, point.y]) {
        // The position being left is part of the path; the break before it goes with it.
        if pending.moved && pending.travel.len() < MAX_PENDING_TRAVEL {
            pending.travel.push(RetainedSculptSample {
                step: pending.latest_step.clone(),
                pointer: pending.latest_pointer,
                break_before: std::mem::take(&mut pending.break_before_latest),
            });
        }
        pending.latest_pointer = [point.x, point.y];
        pending.moved = true;
        // A new sample after a gap moves the break in front of it.
        pending.break_before_latest |= std::mem::take(&mut pending.break_after_latest);
    }
    pending.latest_step = step;
}
