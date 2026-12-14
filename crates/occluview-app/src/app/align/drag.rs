//! Moving a scan by hand while Align Scans is armed.
//!
//! The parent module routes clicks and jobs; this module owns one pointer
//! gesture and its history entry.

use eframe::egui;
use glam::{Affine3A, Vec3};
use occluview_core::SceneMeshId;

use crate::align::drag::{
    constrain_translation, mm_per_pixel, rotation_about_pivot, screen_delta_to_world,
    turn_following_grab, TurnFrame,
};
use crate::edit_mode::EditModeCommand;
use crate::i18n::message_id;
use crate::viewer::pick_scene_hit;

use super::super::SceneContext;
use super::layer_of;

mod replay;
#[cfg(test)]
mod tests;

/// One frame's viewport rectangle, pointer travel, and whether the step turns.
#[derive(Clone, Copy)]
struct DragFrame {
    viewport: egui::Rect,
    motion: egui::Vec2,
    turning: bool,
}

/// The raw pointer state captured once per frame, before event replay.
struct AlignDragInput {
    events: Vec<egui::Event>,
    primary_down: bool,
    pointer_pos: Option<egui::Pos2>,
    pointer_delta: egui::Vec2,
    modifiers: egui::Modifiers,
}

/// Replay bookkeeping for one frame: modifiers, last pointer, and ownership.
struct DragReplayState {
    had_drag: bool,
    modifiers: egui::Modifiers,
    fallback_previous: Option<egui::Pos2>,
    owned: bool,
    saw_pointer_move: bool,
}

impl DragReplayState {
    fn new(
        had_drag: bool,
        last_modifiers: Option<egui::Modifiers>,
        input: &AlignDragInput,
    ) -> Self {
        Self {
            had_drag,
            modifiers: if had_drag {
                last_modifiers.unwrap_or(input.modifiers)
            } else {
                input.modifiers
            },
            fallback_previous: input
                .pointer_pos
                .map(|position| position - input.pointer_delta),
            owned: had_drag,
            saw_pointer_move: false,
        }
    }
}

/// An open hand drag: the layer, its start pose, and the grabbed surface point.
#[derive(Clone, Copy)]
pub(crate) struct AlignDrag {
    pub(in crate::app) layer: SceneMeshId,
    /// Its pose when the gesture began, so the whole drag is one undo step.
    pub(in crate::app) start: Affine3A,
    /// The grabbed surface point in the layer's local frame; Ctrl steps map it through the live pose.
    pub(in crate::app) grab_local: Vec3,
}

impl SceneContext<'_> {
    /// Drop the open drag and its per-frame state; the layer keeps the drawn pose.
    pub(in crate::app) fn discard_align_drag(&mut self) {
        self.tools.align.drag = None;
        self.tools.align.drag_last_pointer_pos = None;
        self.tools.align.drag_modifiers = None;
        self.tools.align.drag_pose_changed = false;
        self.document.unsaved_drag_pose = false;
    }

    /// Begin, continue, or finish a hand drag; any layer under the press moves,
    /// fixed scan included. Returns whether the gesture consumed viewport input.
    pub(super) fn handle_align_drag(
        &mut self,
        response: &egui::Response,
        ctx: &egui::Context,
    ) -> bool {
        // Manually tab only: in Automatically a press is a landmark and egui would turn a click into a drag.
        if self.tools.align.tab != crate::align::panel::AlignTab::Manually {
            return self.finish_align_drag();
        }
        let mut input = ctx.input(|input| AlignDragInput {
            events: input.events.clone(),
            primary_down: input.pointer.button_down(egui::PointerButton::Primary),
            pointer_pos: input.pointer.hover_pos(),
            pointer_delta: input.pointer.delta(),
            modifiers: input.modifiers,
        });
        let had_drag = self.tools.align.drag.is_some();
        let mut replay = DragReplayState::new(had_drag, self.tools.align.drag_modifiers, &input);

        // A complete gesture can arrive in one frame, before the final button state says it is up.
        self.replay_align_drag_events(
            response,
            ctx,
            std::mem::take(&mut input.events),
            &mut replay,
        );
        self.apply_aggregate_drag_motion(response, ctx, &input, &mut replay);

        // Some backends change button state without a release event; close the gesture anyway.
        if self.tools.align.drag.is_some() && !input.primary_down {
            self.finish_align_drag();
            replay.owned = true;
        }
        replay.owned
    }

    fn begin_align_drag_at(&mut self, response: &egui::Response, grab: egui::Pos2) -> bool {
        let Some((camera, scene)) = self.render.camera.zip(self.document.scene.clone()) else {
            return false;
        };
        // Prefer the moving scan where arches overlap, then fall back to the general scene pick.
        let hit = self
            .tools
            .align
            .tool
            .moving_layer()
            .and_then(|moving| {
                crate::viewer::pick_layer_hit(&camera, response.rect, grab, &scene, moving)
            })
            .or_else(|| pick_scene_hit(&camera, response.rect, grab, &scene));
        let Some(hit) = hit else {
            return false;
        };
        let Some(entry) = scene.meshes().get(hit.layer_index) else {
            return false;
        };
        // Keep the pressed point in local space so a later translation carries it; a non-invertible
        // pose falls back to the center.
        let inverse = entry.transform.inverse();
        let mapped = if inverse.is_finite() {
            inverse.transform_point3(hit.point)
        } else {
            entry.mesh.bbox_cached().center()
        };
        self.tools.align.drag = Some(AlignDrag {
            layer: hit.layer_id,
            start: entry.transform,
            grab_local: mapped,
        });
        self.tools.align.drag_pose_changed = false;
        true
    }

    /// Apply one pointer segment while keeping the gesture's history boundary intact.
    fn apply_align_drag_motion(
        &mut self,
        response: &egui::Response,
        ctx: &egui::Context,
        motion: egui::Vec2,
        turning: bool,
    ) -> bool {
        let Some(drag) = self.tools.align.drag else {
            return false;
        };
        if motion.length_sq() <= f32::EPSILON {
            return true;
        }
        let Some(camera) = self.render.camera else {
            return true;
        };
        let frame = DragFrame {
            viewport: response.rect,
            motion,
            turning,
        };
        let Some(step) = self.align_drag_step(drag, &camera, frame) else {
            // The scene or layer went away mid-gesture; keep owning the drag so release closes it.
            return true;
        };
        let current_pose = self
            .document
            .scene
            .as_ref()
            .and_then(|scene| layer_of(scene, drag.layer))
            .map(|entry| entry.transform);
        let Some(current_pose) = current_pose else {
            return true;
        };
        if step * current_pose == current_pose {
            return true;
        }
        if !self.tools.align.drag_pose_changed {
            // The first segment that changes the pose starts the edit and clears the stale fit.
            self.forget_align_fit(&self.ui.locale.tr(message_id!("align-status-moving-hand")));
            if let Some(name) = self.layer_display_name(drag.layer) {
                self.tools.align.status = Some(
                    self.ui
                        .locale
                        .tr_with(message_id!("align-drag-moving"), &[("name", &name)]),
                );
            }
            self.tools.align.drag_pose_changed = true;
        }
        self.nudge_align_layer(drag.layer, step);
        ctx.request_repaint();
        true
    }

    /// World-space step for one drag frame. `None` only when a Ctrl turn's scene or layer is gone.
    fn align_drag_step(
        &self,
        drag: AlignDrag,
        camera: &occluview_core::Camera,
        frame: DragFrame,
    ) -> Option<Affine3A> {
        let DragFrame {
            viewport,
            motion,
            turning,
        } = frame;
        if !turning {
            let right = camera
                .view_direction()
                .cross(camera.view_up())
                .normalize_or_zero();
            let world_per_pixel = mm_per_pixel(
                camera.orthographic_height,
                viewport.height(),
            );
            let moved = screen_delta_to_world(
                motion,
                right,
                camera.view_up(),
                world_per_pixel,
            );
            return Some(Affine3A::from_translation(
                constrain_translation(
                    moved,
                    self.tools.align.constraint,
                    -camera.view_direction(),
                ),
            ));
        }
        // A Ctrl-drag is a turn, so the translation constraint chips do not apply.
        let (grabbed, turn_frame) = self.align_turn_frame(drag, camera)?;
        let travel = screen_delta_to_world(
            motion,
            turn_frame.camera_right,
            turn_frame.camera_up,
            mm_per_pixel(camera.orthographic_height, viewport.height()),
        );
        Some(rotation_about_pivot(
            turn_following_grab(grabbed, travel, turn_frame),
            turn_frame.centre,
        ))
    }

    /// The grabbed point now and the frame a Ctrl-drag turns in, both read through the live pose.
    fn align_turn_frame(
        &self,
        drag: AlignDrag,
        camera: &occluview_core::Camera,
    ) -> Option<(Vec3, TurnFrame)> {
        let scene = self.document.scene.as_ref()?;
        let entry = layer_of(scene, drag.layer)?;
        let bounds = entry.mesh.bbox_cached();
        let pose_scale = entry
            .transform
            .matrix3
            .x_axis
            .length()
            .max(entry.transform.matrix3.y_axis.length())
            .max(entry.transform.matrix3.z_axis.length());
        let view = camera.view_direction();
        Some((
            entry.transform.transform_point3(drag.grab_local),
            TurnFrame {
                toward_viewer: -view,
                camera_right: view.cross(camera.view_up()).normalize_or_zero(),
                camera_up: camera.view_up(),
                centre: entry.transform.transform_point3(bounds.center()),
                radius: bounds.size().length() * 0.5 * pose_scale,
            },
        ))
    }

    /// Draw the turn ball while a Ctrl-drag has a resolved pivot.
    pub(super) fn paint_align_turn_ball(
        &self,
        painter: &egui::Painter,
        viewport: egui::Rect,
    ) {
        let turning = self
            .tools
            .align
            .drag_modifiers
            .is_some_and(|modifiers| modifiers.ctrl || modifiers.command);
        let (Some(drag), Some(camera), true) = (self.tools.align.drag, self.render.camera, turning)
        else {
            return;
        };
        let Some((_, turn_frame)) = self.align_turn_frame(drag, &camera) else {
            return;
        };
        let Some((centre, _)) =
            crate::viewer::project_world_to_viewport(&camera, viewport, turn_frame.centre)
        else {
            return;
        };
        let world_per_pixel =
            mm_per_pixel(camera.orthographic_height, viewport.height());
        crate::align::overlay::paint_turn_ball(
            painter,
            centre,
            turn_frame.radius / world_per_pixel,
        );
    }

    /// Apply one drag step to the live scene without touching history; the gesture is one undo step.
    pub(in crate::app) fn nudge_align_layer(&mut self, layer: SceneMeshId, step: Affine3A) {
        let started_at = self.tools.align.drag.map(|drag| drag.start);
        let Some(live) = self.document.live_scene_mut() else {
            return;
        };
        let mut pose = None;
        if let Some(entry) = live
            .meshes_mut()
            .iter_mut()
            .find(|entry| entry.id() == layer)
        {
            entry.transform = step * entry.transform;
            pose = Some(entry.transform);
        }
        self.mark_scene_materials_changed();
        // Track the open drag separately so returning to its start keeps an older committed edit.
        let Some(pose) = pose else {
            return;
        };
        self.document.unsaved_drag_pose = Some(pose) != started_at;
    }

    /// Commit the open drag as one history step and report the moved distance.
    /// The value is the change of the pose translation, so a Ctrl turn reports
    /// the motion of the layer's local origin.
    /// Returns false when there is no drag, the layer left the scene, the pose
    /// did not change, or the history step is refused.
    pub(in crate::app) fn finish_align_drag(&mut self) -> bool {
        self.document.unsaved_drag_pose = false;
        self.tools.align.drag_last_pointer_pos = None;
        self.tools.align.drag_modifiers = None;
        self.tools.align.drag_pose_changed = false;
        let Some(drag) = self.tools.align.drag.take() else {
            return false;
        };
        let Some(scene) = self.document.scene.clone() else {
            return false;
        };
        let Some(current) = layer_of(&scene, drag.layer).map(|entry| entry.transform) else {
            return false;
        };
        if current == drag.start {
            return false;
        }
        // Rewind to the pre-drag pose, open one history step, then re-apply the final pose.
        let mut before = scene.as_ref().clone();
        if let Some(entry) = before
            .meshes_mut()
            .iter_mut()
            .find(|entry| entry.id() == drag.layer)
        {
            entry.transform = drag.start;
        }
        // Mark unsaved first: a busy edit state can still refuse the history step.
        self.document.mark_mesh_edits_unsaved(drag.layer);
        let Some(token) = self.document.edit_mode.begin_scene_edit(
            &before,
            drag.layer,
            EditModeCommand::MoveLayer,
        ) else {
            self.tools.align.status = Some(self.ui.locale.tr(message_id!("align-drag-unrecorded")));
            return false;
        };
        let mut after = before;
        if let Some(entry) = after
            .meshes_mut()
            .iter_mut()
            .find(|entry| entry.id() == drag.layer)
        {
            entry.transform = current;
        }
        self.document
            .edit_mode
            .finish_scene_edit_success(token, &after);
        self.set_scene(after, false);
        let moved_mm = f64::from((current.translation - drag.start.translation).length());
        let number_format = self.ui.locale.number_format();
        let name = self
            .layer_display_name(drag.layer)
            .unwrap_or_else(|| self.ui.locale.tr(message_id!("align-status-one-scan")));
        // Teardown first so its status cannot overwrite the movement result.
        self.forget_align_fit(&self.ui.locale.tr(message_id!("align-status-moved-hand")));
        self.tools.align.status = Some(self.ui.locale.tr_with(
            message_id!("align-drag-moved"),
            &[
                ("name", &name),
                ("moved", &number_format.decimal(moved_mm, 2)),
            ],
        ));
        true
    }

    /// Roll the in-progress drag back when focus leaves the window; earlier completed moves stay.
    pub(in crate::app) fn rollback_align_drag(&mut self) {
        let drag = self.tools.align.drag.take();
        self.discard_align_drag();
        let Some(drag) = drag else {
            return;
        };
        let changed = self.document.live_scene_mut().is_some_and(|live| {
            let Some(entry) = live
                .meshes_mut()
                .iter_mut()
                .find(|entry| entry.id() == drag.layer)
            else {
                return false;
            };
            let changed = entry.transform != drag.start;
            entry.transform = drag.start;
            changed
        });
        if changed {
            self.mark_scene_materials_changed();
        }
    }
}
