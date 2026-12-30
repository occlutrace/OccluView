//! One frame of the sculpt pointer gesture: events in order, presses queued until
//! the worker is quiescent, then the release drains and commits.

mod presses;

use eframe::egui;

use crate::sculpt::kernel::BrushRayStep;
use crate::sculpt::tool::HOLD_DAB_INTERVAL_SEC;

use super::super::SceneContext;
use super::input::{
    SculptDispatchResult, SculptEventState, SculptFrameState, SculptPointerEvent,
    SculptPointerInput, SculptRaySample, SculptSampleAdmission, SculptTargetRaySample,
    collect_sculpt_pointer_events, pointer_changed,
};

/// Maximum accumulated hold time before a held dab is admitted in seconds.
const SCULPT_HOLD_DAB_MAX_SEC: f32 = 0.12;
/// The longest stretch of time the pointer events of one frame are spread over.
const MAX_FRAME_INPUT_MS: f64 = 250.0;
const MILLIS_PER_SECOND: f64 = 1000.0;

/// What one frame of egui input says to the brush.
struct FrameInput {
    events: Vec<SculptPointerEvent>,
    down: bool,
    pointer: Option<egui::Pos2>,
    dt: f32,
    modifiers: egui::Modifiers,
    now_ms: f64,
}

fn read_frame_input(input: &egui::InputState, previous_modifiers: egui::Modifiers) -> FrameInput {
    let mut events =
        collect_sculpt_pointer_events(&input.raw.events, previous_modifiers, input.modifiers);
    let has_press_event = events.iter().any(|event| {
        matches!(
            event,
            SculptPointerEvent::PrimaryButton { pressed: true, .. }
        )
    });
    // Synthetic input can move PointerState without a raw button event.
    if input.pointer.button_pressed(egui::PointerButton::Primary)
        && !has_press_event
        && let Some(position) = input.pointer.interact_pos()
    {
        events.insert(
            0,
            SculptPointerEvent::PrimaryButton {
                pos: position,
                pressed: true,
                modifiers: input.modifiers,
            },
        );
    }
    FrameInput {
        events,
        down: input.pointer.button_down(egui::PointerButton::Primary),
        pointer: input.pointer.interact_pos(),
        dt: input.stable_dt,
        modifiers: input.modifiers,
        now_ms: input.time * MILLIS_PER_SECOND,
    }
}

impl SceneContext<'_> {
    /// Returns `true` when the sculpt brush owns this frame's viewport input.
    pub(in crate::app) fn handle_sculpt_drag(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
        pan_drag_active: bool,
    ) -> bool {
        self.poll_sculpt_preparation(ctx);
        if !self.document.edit_mode.has_active_session() {
            if self.tools.sculpt.armed.is_some() || self.tools.sculpt.stroke.is_some() {
                self.abort_sculpt_stroke();
                self.tools.sculpt.disarm();
            }
            return false;
        }
        let Some(kind) = self.tools.sculpt.armed else {
            return false;
        };
        if pan_drag_active {
            self.tools.sculpt.pending_presses.clear();
            if !self.commit_sculpt_stroke(ctx) {
                return true;
            }
            return false;
        }

        let previous_modifiers = self.tools.sculpt.pointer_modifiers;
        let FrameInput {
            events: pointer_events,
            down,
            pointer,
            dt,
            modifiers: frame_modifiers,
            now_ms,
        } = ctx.input(|input| read_frame_input(input, previous_modifiers));
        self.tools.sculpt.pointer_modifiers = frame_modifiers;
        let viewport_pointer =
            pointer.filter(|point| self.viewport_press_owned(ctx, response, *point));
        // The events of a frame arrived over the time since the last one, however long it was.
        let since_ms = self
            .tools
            .sculpt
            .input_at_ms
            .max(now_ms - MAX_FRAME_INPUT_MS)
            .min(now_ms);
        let dispatch = self.dispatch_pointer_events(SculptPointerInput {
            ctx,
            response,
            kind,
            primary_down: down,
            events: pointer_events,
            since_ms,
            now_ms,
        });
        self.tools.sculpt.input_at_ms = now_ms;
        let frame = SculptFrameState {
            kind,
            down,
            viewport_pointer,
            modifiers: frame_modifiers,
            dt,
            sampled_active_event: dispatch.sampled_active_event,
            pressed: dispatch.pressed,
        };
        self.update_pending_pointer(ctx, response, frame);

        if frame.pressed && self.tools.sculpt.stroke.is_some() && !self.commit_sculpt_stroke(ctx) {
            return true;
        }
        if self.process_next_pending_press(ctx) {
            return true;
        }
        self.finish_frame(ctx, response, frame)
    }

    fn finish_frame(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
        frame: SculptFrameState,
    ) -> bool {
        if !frame.down {
            return self.finish_released_frame(ctx, response, frame);
        }
        let Some(pointer) = frame.viewport_pointer else {
            if self.tools.sculpt.stroke.is_some() {
                self.break_path();
                ctx.request_repaint();
                return true;
            }
            return false;
        };
        if frame.sampled_active_event {
            ctx.request_repaint();
            return true;
        }
        let Some(stroke_layer) = self
            .tools
            .sculpt
            .stroke
            .as_ref()
            .map(|stroke| stroke.layer_id)
        else {
            ctx.request_repaint();
            return true;
        };
        let target_layer = self
            .document
            .scene
            .as_ref()
            .and_then(|scene| self.sculpt_target_layer_id(scene));
        if target_layer != Some(stroke_layer) {
            self.abort_sculpt_stroke();
            return true;
        }
        if !self.flush_retained_sculpt_samples() {
            ctx.request_repaint();
            return true;
        }
        self.submit_hold_or_move(ctx, response, pointer, frame)
    }

    fn submit_hold_or_move(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
        pointer: egui::Pos2,
        frame: SculptFrameState,
    ) -> bool {
        let (input_pointer, path_break_pending, previous_hold_seconds) =
            self.tools.sculpt.stroke.as_ref().map_or(
                ([pointer.x, pointer.y], false, 0.0),
                |stroke| {
                    (
                        stroke.input_pointer,
                        stroke.path_break_pending,
                        stroke.hold_seconds,
                    )
                },
            );
        let is_moving =
            path_break_pending || pointer_changed(input_pointer, [pointer.x, pointer.y]);
        let hold_seconds = if is_moving {
            0.0
        } else {
            (previous_hold_seconds + frame.dt.max(0.0)).min(SCULPT_HOLD_DAB_MAX_SEC)
        };
        if !is_moving && hold_seconds < HOLD_DAB_INTERVAL_SEC {
            if let Some(stroke) = self.tools.sculpt.stroke.as_mut() {
                stroke.hold_seconds = hold_seconds;
            }
            ctx.request_repaint();
            return true;
        }
        let sample = SculptRaySample::new(
            response.rect,
            pointer,
            frame.kind,
            frame.modifiers,
            !is_moving,
        );
        if let Some(step) = self.sculpt_pointer_ray_step(ctx, sample) {
            let admission = self.submit_retained_sculpt_sample(step, [pointer.x, pointer.y]);
            if admission != SculptSampleAdmission::Overflow {
                self.render.invalidation.request_redraw();
            } else if let Some(stroke) = self.tools.sculpt.stroke.as_mut() {
                stroke.hold_seconds = hold_seconds;
            }
        }
        ctx.request_repaint();
        true
    }

    fn finish_released_frame(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
        frame: SculptFrameState,
    ) -> bool {
        let Some((release_pending, path_break_pending)) = self
            .tools
            .sculpt
            .stroke
            .as_ref()
            .map(|stroke| (stroke.release_pending, stroke.path_break_pending))
        else {
            return false;
        };
        if release_pending {
            // The release performs the final drain and retries on failure.
            let _ = self.commit_sculpt_stroke(ctx);
            return true;
        }
        if let Some(pointer) = frame.viewport_pointer.filter(|pointer| {
            path_break_pending
                || self.tools.sculpt.stroke.as_ref().is_some_and(|stroke| {
                    pointer_changed(stroke.input_pointer, [pointer.x, pointer.y])
                })
        }) {
            let sample =
                SculptRaySample::new(response.rect, pointer, frame.kind, frame.modifiers, false);
            if let Some(step) = self.sculpt_pointer_ray_step(ctx, sample) {
                let admission = self.submit_retained_sculpt_sample(step, [pointer.x, pointer.y]);
                if admission == SculptSampleAdmission::Overflow {
                    ctx.request_repaint();
                    return true;
                }
                if let Some(stroke) = self.tools.sculpt.stroke.as_mut() {
                    stroke.release_pending = true;
                }
            }
        }
        // The commit result controls only the next frame's finish retry.
        let _ = self.commit_sculpt_stroke(ctx);
        true
    }

    fn dispatch_pointer_events(&mut self, input: SculptPointerInput<'_>) -> SculptDispatchResult {
        // Undo this frame's button events to recover the state before them.
        let mut button_down = input.primary_down;
        for event in input.events.iter().rev() {
            if let SculptPointerEvent::PrimaryButton { pressed, .. } = event {
                button_down = !pressed;
            }
        }
        let mut state = SculptEventState {
            button_down,
            active_drag_sampling: self.tools.sculpt.stroke.is_some(),
            progress: SculptDispatchResult::default(),
        };
        let events = u32::try_from(input.events.len().max(1)).unwrap_or(u32::MAX);
        let step_ms = (input.now_ms - input.since_ms) / f64::from(events);
        let mut at_ms = input.since_ms;
        for event in input.events.iter().copied() {
            at_ms += step_ms;
            self.tools.sculpt.input_at_ms = at_ms;
            self.dispatch_pointer_event(&input, event, &mut state);
        }
        state.progress
    }

    fn dispatch_pointer_event(
        &mut self,
        input: &SculptPointerInput<'_>,
        event: SculptPointerEvent,
        state: &mut SculptEventState,
    ) {
        match event {
            SculptPointerEvent::Moved(point, modifiers) => {
                self.handle_pointer_move(input, point, modifiers, state);
            }
            SculptPointerEvent::PrimaryButton {
                pos: point,
                pressed: true,
                modifiers,
            } => {
                self.handle_pointer_press(input, point, modifiers, state);
            }
            SculptPointerEvent::PrimaryButton {
                pos: point,
                pressed: false,
                modifiers,
            } => {
                self.handle_pointer_release(input, point, modifiers, state);
            }
        }
    }

    fn handle_pointer_move(
        &mut self,
        input: &SculptPointerInput<'_>,
        point: egui::Pos2,
        modifiers: egui::Modifiers,
        state: &mut SculptEventState,
    ) {
        if !self.viewport_press_owned(input.ctx, input.response, point) {
            self.break_path();
            return;
        }
        let Some(index) = self.latest_unreleased_press() else {
            if state.button_down && state.active_drag_sampling {
                let sample =
                    SculptRaySample::new(input.response.rect, point, input.kind, modifiers, false);
                state.progress.sampled_active_event =
                    self.submit_active_sculpt_sample(input.ctx, sample, !input.primary_down)
                        || state.progress.sampled_active_event;
            }
            return;
        };
        let sample = SculptRaySample::new(input.response.rect, point, input.kind, modifiers, false);
        self.update_pending_endpoint(input.ctx, sample, index);
    }

    fn handle_pointer_press(
        &mut self,
        input: &SculptPointerInput<'_>,
        point: egui::Pos2,
        modifiers: egui::Modifiers,
        state: &mut SculptEventState,
    ) {
        state.button_down = true;
        state.active_drag_sampling = false;
        // A press after Done belongs to no session; queued earlier ones still run.
        if self.tools.sculpt.finish_requested
            || !self.viewport_press_owned(input.ctx, input.response, point)
        {
            return;
        }
        state.progress.pressed = true;
        let sample = SculptRaySample::new(input.response.rect, point, input.kind, modifiers, false);
        let Some(pending) = self.pending_sculpt_press(input.ctx, sample) else {
            return;
        };
        if !self.tools.sculpt.queue_pending_press(pending) {
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("sculpt-preparing")),
            );
        }
    }

    fn handle_pointer_release(
        &mut self,
        input: &SculptPointerInput<'_>,
        point: egui::Pos2,
        modifiers: egui::Modifiers,
        state: &mut SculptEventState,
    ) {
        let was_down = state.button_down;
        state.button_down = false;
        let Some(index) = self.latest_unreleased_press() else {
            if was_down && state.active_drag_sampling {
                if self.viewport_press_owned(input.ctx, input.response, point) {
                    let sample = SculptRaySample::new(
                        input.response.rect,
                        point,
                        input.kind,
                        modifiers,
                        false,
                    );
                    state.progress.sampled_active_event = self
                        .submit_active_sculpt_sample(input.ctx, sample, true)
                        || state.progress.sampled_active_event;
                } else {
                    self.break_path();
                }
            }
            state.active_drag_sampling = false;
            return;
        };
        if self.viewport_press_owned(input.ctx, input.response, point) {
            let sample =
                SculptRaySample::new(input.response.rect, point, input.kind, modifiers, false);
            self.update_pending_endpoint(input.ctx, sample, index);
        }
        if let Some(pending) = self.tools.sculpt.pending_presses.get_mut(index) {
            pending.released = true;
        }
        state.active_drag_sampling = false;
    }

    fn break_path(&mut self) {
        if let Some(pending) = self
            .tools
            .sculpt
            .pending_presses
            .iter_mut()
            .rfind(|pending| !pending.released)
        {
            pending.break_after_latest = true;
        } else if let Some(stroke) = self.tools.sculpt.stroke.as_mut() {
            stroke.path_break_pending = true;
        }
    }

    /// Local ray step for one sample; `None` without a worker or a resolvable ray.
    pub(super) fn sculpt_pointer_ray_step(
        &self,
        ctx: &egui::Context,
        sample: SculptRaySample,
    ) -> Option<BrushRayStep> {
        let worker = self.tools.sculpt.worker.as_ref()?;
        self.sculpt_pending_ray_step(
            ctx,
            SculptTargetRaySample {
                sample,
                world_to_local: worker.world_to_local,
                local_per_world: worker.local_per_world,
            },
        )
    }
}
