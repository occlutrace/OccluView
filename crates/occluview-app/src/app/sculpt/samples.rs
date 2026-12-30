//! Retaining, flushing, and submitting sculpt samples.

use eframe::egui;

use crate::app::SceneContext;
use crate::mesh_editor::overlay;
use crate::sculpt::kernel::BrushRayStep;
use crate::sculpt::tool::{PendingSculptPress, RetainedSculptSample, uniform_scale_factor};

use super::geometry::sculpt_target;
use super::input::{
    SculptRaySample, SculptSampleAdmission, SculptTargetRaySample, pointer_changed,
};
use super::stroke::{BrushSettings, LocalBrushRayInput, local_brush_ray_step};

impl SceneContext<'_> {
    /// Retries retained samples in order and stops at the first refused path break or
    /// step; `false` while work remains.
    pub(super) fn flush_retained_sculpt_samples(&mut self) -> bool {
        let Some(worker) = self.tools.sculpt.worker.as_ref() else {
            return self
                .tools
                .sculpt
                .stroke
                .as_ref()
                .is_none_or(|stroke| stroke.retained_samples.is_empty());
        };
        let Some(stroke) = self.tools.sculpt.stroke.as_mut() else {
            return true;
        };
        loop {
            let Some(sample) = stroke.retained_samples.front() else {
                return true;
            };
            if sample.break_before {
                if !worker.try_break_ray_path() {
                    return false;
                }
                if let Some(sample) = stroke.retained_samples.front_mut() {
                    sample.break_before = false;
                }
            }
            let Some(step) = stroke
                .retained_samples
                .front()
                .map(|sample| sample.step.clone())
            else {
                return true;
            };
            if !worker.try_apply_ray_step(step) {
                return false;
            }
            let Some(sample) = stroke.retained_samples.pop_front() else {
                return true;
            };
            stroke.last_pointer = sample.pointer;
            stroke.last_ray = Some(sample.step);
            stroke.hold_seconds = 0.0;
        }
    }

    /// Send the sample now or retain it behind earlier samples; a missing worker or full
    /// queue cancels the stroke and returns `Overflow`.
    pub(super) fn submit_retained_sculpt_sample(
        &mut self,
        step: BrushRayStep,
        pointer: [f32; 2],
    ) -> SculptSampleAdmission {
        // A partial drain leaves retained samples for the queue check below.
        let _ = self.flush_retained_sculpt_samples();
        let Some(worker) = self.tools.sculpt.worker.as_ref() else {
            self.cancel_overflowed_stroke();
            return SculptSampleAdmission::Overflow;
        };
        let stroke = self.tools.sculpt.stroke.as_ref();
        let retained_queue_nonempty =
            stroke.is_some_and(|stroke| !stroke.retained_samples.is_empty());
        let break_pending = stroke.is_some_and(|stroke| stroke.path_break_pending);
        if retained_queue_nonempty {
            return self.retain_sample(step, pointer, break_pending);
        }
        if break_pending {
            if worker.try_break_ray_path() {
                if let Some(stroke) = self.tools.sculpt.stroke.as_mut() {
                    stroke.path_break_pending = false;
                }
            } else {
                return self.retain_sample(step, pointer, true);
            }
        }
        if worker.try_apply_ray_step(step.clone()) {
            if let Some(stroke) = self.tools.sculpt.stroke.as_mut() {
                stroke.last_pointer = pointer;
                stroke.input_pointer = pointer;
                stroke.last_ray = Some(step);
                stroke.hold_seconds = 0.0;
            }
            SculptSampleAdmission::Queued
        } else {
            self.retain_sample(step, pointer, false)
        }
    }

    fn retain_sample(
        &mut self,
        step: BrushRayStep,
        pointer: [f32; 2],
        break_before: bool,
    ) -> SculptSampleAdmission {
        let retained = self.tools.sculpt.stroke.as_mut().is_some_and(|stroke| {
            let retained = stroke.retain_sample(RetainedSculptSample {
                step: step.clone(),
                pointer,
                break_before,
            });
            if retained {
                if break_before {
                    stroke.path_break_pending = false;
                }
                stroke.last_ray = Some(step);
                stroke.hold_seconds = 0.0;
            }
            retained
        });
        if retained {
            SculptSampleAdmission::Retained
        } else {
            self.cancel_overflowed_stroke();
            SculptSampleAdmission::Overflow
        }
    }

    fn cancel_overflowed_stroke(&mut self) {
        self.abort_sculpt_stroke();
        self.scene_ui.status_message = Some(
            self.ui
                .locale
                .tr(crate::i18n::message_id!("sculpt-input-overflow")),
        );
    }

    /// Apply an active-drag event with its own modifier state; `true` when a sample is
    /// submitted or a flush is pending.
    pub(super) fn submit_active_sculpt_sample(
        &mut self,
        ctx: &egui::Context,
        sample: SculptRaySample,
        released: bool,
    ) -> bool {
        let Some((input_pointer, path_break_pending)) = self
            .tools
            .sculpt
            .stroke
            .as_ref()
            .map(|stroke| (stroke.input_pointer, stroke.path_break_pending))
        else {
            return false;
        };
        let point = [sample.pointer.x, sample.pointer.y];
        let queue_drained = self.flush_retained_sculpt_samples();
        let moving = path_break_pending || pointer_changed(input_pointer, point);
        if !moving {
            return !queue_drained;
        }
        let Some(step) = self.sculpt_pointer_ray_step(ctx, sample) else {
            return false;
        };
        let _admission = self.submit_retained_sculpt_sample(step.clone(), point);
        if let Some(stroke) = self.tools.sculpt.stroke.as_mut()
            && released
        {
            stroke.release_pending = true;
        }
        self.render.invalidation.request_redraw();
        true
    }

    /// Press captured before a session exists; `None` when the target, its uniform scale
    /// or the ray is unavailable.
    pub(super) fn pending_sculpt_press(
        &self,
        ctx: &egui::Context,
        sample: SculptRaySample,
    ) -> Option<PendingSculptPress> {
        let scene = self.document.scene.as_ref()?;
        let (index, layer_id) = sculpt_target(scene, self.document.edit_mode.session_layer_id())?;
        let entry = scene.meshes().get(index)?;
        let scale = uniform_scale_factor(&entry.transform)?;
        let world_to_local = entry.transform.inverse();
        let local_per_world = 1.0 / scale;
        let step = self.sculpt_pending_ray_step(
            ctx,
            SculptTargetRaySample {
                sample,
                world_to_local,
                local_per_world,
            },
        )?;
        Some(PendingSculptPress {
            layer_id,
            topology_id: entry.mesh.topology_id(),
            world_to_local,
            local_per_world,
            press_pointer: [sample.pointer.x, sample.pointer.y],
            latest_pointer: [sample.pointer.x, sample.pointer.y],
            start_step: step.clone(),
            latest_step: step,
            moved: false,
            break_before_latest: false,
            break_after_latest: false,
            released: false,
            travel: Vec::new(),
        })
    }

    /// Local ray step from the live camera and brush settings; no worker is required.
    pub(super) fn sculpt_pending_ray_step(
        &self,
        ctx: &egui::Context,
        target: SculptTargetRaySample,
    ) -> Option<BrushRayStep> {
        let SculptTargetRaySample {
            sample,
            world_to_local,
            local_per_world,
        } = target;
        let mut camera = *self.render.camera.as_ref()?;
        let scene = self.document.scene.as_ref()?;
        let bounds = self.effective_scene_bbox(scene);
        camera.fit_clip_planes_to_bbox(bounds);
        let clip_plane = self.active_viewport_clip_plane(bounds);
        let tip = overlay::sculpt_tip(ctx, self.scene_key);
        let step = local_brush_ray_step(LocalBrushRayInput {
            camera: &camera,
            viewport_rect: sample.viewport_rect,
            pointer: sample.pointer,
            world_to_local,
            local_per_world,
            clip_plane,
            brush: BrushSettings {
                kind: sample.kind,
                tip,
                shift: sample.shift,
                command: sample.command,
                radius_world_mm: overlay::sculpt_radius_mm(ctx, self.scene_key, tip),
                strength: overlay::sculpt_strength(ctx, self.scene_key, sample.kind),
                hold: sample.hold,
            },
        })?;
        Some(BrushRayStep {
            at_ms: self.tools.sculpt.input_at_ms,
            ..step
        })
    }
}
