//! Viewport orchestration for the interactive Bridge Split separator disc.
//!
//! Starts the tool from a layer, routes pointer and wheel input to the disc and
//! the Section panel, polls the split worker, and applies the preview through
//! the edit-mode transaction. The scene orchestrator calls
//! `show_bridge_split_overlay` and treats `true` as consumed input.

use eframe::egui;
use occluview_core::{Camera, Scene, SceneMesh, SceneMeshId};

use super::SceneContext;
use crate::bridge_split::{BridgeSplitMode, BridgeSplitTarget, apply_preview_to_scene};
use crate::bridge_split_overlay::{
    BridgeSplitPanelAction, BridgeSplitPanelState, SeparatorDisc, paint_separator_disc, show_panel,
};
use crate::cut::cut_manipulator::{CutCursor, CutFrameInput, SurfaceSample};
use crate::cut::section_view::{SectionMainView, SectionPanelContent, SectionViewFrame};
use crate::edit_mode::{BusyFinish, EditModeCommand};
use crate::viewer::viewport_ray;

/// Fraction of the scene bounding diagonal used as the initial disc radius.
const DISC_RADIUS_WORLD_RATIO: f32 = 0.22;

/// Repaint interval while a planted separator disc is pending, in milliseconds.
const PLANTED_REPAINT_INTERVAL_MS: u64 = 16;

struct BridgeFrameContext<'a> {
    camera: &'a Camera,
    scene: &'a Scene,
    entry: &'a SceneMesh,
    viewport_rect: egui::Rect,
}

struct BridgeSectionInput<'a> {
    ui: &'a mut egui::Ui,
    ctx: &'a egui::Context,
    frame_context: &'a BridgeFrameContext<'a>,
    frame: &'a CutFrameInput,
    panel_zoom_notches: f32,
}

impl SceneContext<'_> {
    pub(super) fn begin_bridge_split_from_layer(&mut self, scene: &Scene, layer_id: SceneMeshId) {
        if self.document.edit_mode.has_active_session() {
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("edit-session-busy")),
            );
            return;
        }
        if self.tools.bridge_split.session().mode() != BridgeSplitMode::Off {
            self.scene_ui.status_message =
                Some(self.ui.locale.tr(crate::i18n::message_id!("bridge-active")));
            return;
        }
        let Some(entry) = scene.meshes().iter().find(|entry| entry.id() == layer_id) else {
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("bridge-target-gone")),
            );
            return;
        };
        if !entry.visible || entry.mesh.is_point_cloud() || entry.mesh.triangle_count() == 0 {
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("bridge-needs-mesh")),
            );
            return;
        }

        let object_radius = {
            let world_diagonal = entry.mesh.bbox().size().length()
                * crate::sculpt::tool::mean_uniform_scale(&entry.transform);
            (DISC_RADIUS_WORLD_RATIO * world_diagonal)
                .max(crate::cut::cut_manipulator::DEFAULT_DISC_RADIUS_MM)
        };

        // Finish the Align transaction before the disc can claim pointer events.
        if self.tools.align.tool.is_armed() {
            let ctx = self.ui.repaint_ctx.clone();
            self.finish_align_session(&ctx);
        }
        self.tools.cut_view.disable();
        self.tools.measure.disarm();
        self.document.mesh_selection_drag = None;
        self.tools.bridge_split.start(entry);
        self.tools.bridge_split_disc.arm_with_radius(object_radius);
        // Warm the BVH off-thread so the first hover does not block.
        let repaint = self.ui.repaint_ctx.clone();
        self.tools
            .bridge_split
            .warm_source(std::sync::Arc::new(move || repaint.request_repaint()));
        self.tools.bridge_split_section.reset();
        self.render.invalidation.overlay_tools_changed();
        self.scene_ui.status_message = Some(
            self.ui
                .locale
                .tr(crate::i18n::message_id!("bridge-place-disc")),
        );
        self.ui.repaint_ctx.request_repaint();
    }

    /// Draw the overlay and return true when it consumed this frame's pointer
    /// input or ended the tool.
    pub(super) fn show_bridge_split_overlay(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        ctx: &egui::Context,
    ) -> bool {
        if !self.tools.bridge_split_active() {
            return false;
        }
        let Some(scene) = self.document.scene.clone() else {
            self.cancel_bridge_split_with(crate::i18n::message_id!("bridge-canceled-scene"));
            return false;
        };
        let Some(camera) = self.render.camera else {
            self.cancel_bridge_split_with(crate::i18n::message_id!("bridge-canceled-camera"));
            return false;
        };
        let Some(entry) = live_bridge_entry(&scene, self.tools.bridge_split.session().target())
        else {
            self.cancel_bridge_split_with(crate::i18n::message_id!("bridge-canceled-changed"));
            return false;
        };

        self.poll_bridge_split_for_entry(entry, ctx);
        if self.consume_bridge_split_escape(ctx) {
            self.cancel_bridge_split_with(crate::i18n::message_id!("bridge-canceled"));
            return true;
        }

        let frame_context = BridgeFrameContext {
            camera: &camera,
            scene: &scene,
            entry,
            viewport_rect: response.rect,
        };
        let (frame, panel_zoom_notches) = self.build_bridge_split_frame(ctx, &frame_context);
        let update = if self.input_allowed {
            self.update_bridge_split_disc(&frame, entry, ctx)
        } else {
            crate::cut::cut_manipulator::CutUpdate::default()
        };
        let section_consumed = self.show_bridge_split_section(BridgeSectionInput {
            ui,
            ctx,
            frame_context: &frame_context,
            frame: &frame,
            panel_zoom_notches,
        });
        if !self.tools.bridge_split_active() {
            return true;
        }
        let panel_action = self.show_bridge_split_panel(ctx, response.rect);
        if self.apply_bridge_split_panel_action(panel_action, &scene, entry, ctx) {
            return true;
        }
        if matches!(
            self.tools.bridge_split.session().mode(),
            BridgeSplitMode::PlantedPending
        ) {
            ctx.request_repaint_after(std::time::Duration::from_millis(
                PLANTED_REPAINT_INTERVAL_MS,
            ));
        }
        update.consumed_pointer() || panel_action.is_some() || section_consumed
    }

    fn update_bridge_split_disc(
        &mut self,
        frame: &CutFrameInput,
        entry: &SceneMesh,
        ctx: &egui::Context,
    ) -> crate::cut::cut_manipulator::CutUpdate {
        let update = self.tools.bridge_split_disc.update(frame);
        match update.cursor {
            CutCursor::Grab => ctx.set_cursor_icon(egui::CursorIcon::Grab),
            CutCursor::Grabbing => ctx.set_cursor_icon(egui::CursorIcon::Grabbing),
            CutCursor::Default => {}
        }
        if update.planted()
            && let Some(pose) = self.tools.bridge_split_disc.pose()
            && self
                .tools
                .bridge_split
                .session_mut()
                .plant(to_bridge_pose(pose))
                .is_some()
        {
            self.submit_bridge_preview(entry);
        } else if update.pose_changed() {
            self.sync_bridge_split_pose(entry);
        }
        update
    }

    fn sync_bridge_section_view(
        &mut self,
        ctx: &egui::Context,
        frame_context: &BridgeFrameContext<'_>,
        frame: &CutFrameInput,
        panel_zoom_notches: f32,
    ) {
        let section_frame = self
            .tools
            .bridge_split_disc
            .pose()
            .and_then(|pose| SectionViewFrame::new(pose, pose.plane_normal));
        let frame_changed = self.tools.bridge_split_section.sync(section_frame);
        let orientation_changed = self
            .tools
            .bridge_split_section
            .sync_main_view(SectionMainView::from_camera(*frame_context.camera));
        if frame_changed || orientation_changed {
            self.render.invalidation.overlay_tools_changed();
            ctx.request_repaint();
        }
        if panel_zoom_notches != 0.0
            && self.tools.bridge_split_section.zoom_at_cursor(
                frame_context.viewport_rect,
                frame.pointer,
                panel_zoom_notches,
            )
        {
            self.render.invalidation.overlay_tools_changed();
            ctx.request_repaint();
        }
    }

    fn show_bridge_split_section(&mut self, input: BridgeSectionInput<'_>) -> bool {
        let BridgeSectionInput {
            ui,
            ctx,
            frame_context,
            frame,
            panel_zoom_notches,
        } = input;
        self.sync_bridge_section_view(ctx, frame_context, frame, panel_zoom_notches);
        if let Some(pose) = self.tools.bridge_split_disc.pose() {
            paint_separator_disc(
                ui.painter(),
                frame_context.camera,
                frame_context.viewport_rect,
                SeparatorDisc {
                    pose,
                    kerf_mm: self.tools.bridge_split.session().kerf_mm(),
                    mode: self.tools.bridge_split.session().mode(),
                },
            );
        }
        let section = self.section_for_plane(
            frame_context.scene,
            self.tools.bridge_split_section.section_plane(),
        );
        let color_for = super::disc_frame::contour_tint(frame_context.scene);
        if let Some(section) = section.as_deref() {
            crate::cut::cut_overlay::paint_section_contour(
                ui.painter(),
                frame_context.camera,
                frame_context.viewport_rect,
                section,
                &color_for,
            );
        }
        self.maybe_render_bridge_split_section(ctx);
        let unit_display = self.persistence.settings.unit_display;
        let panel = self.tools.bridge_split_section.show(
            ui,
            SectionPanelContent {
                viewport_rect: frame_context.viewport_rect,
                section: section.as_deref(),
                color_for: &color_for,
                locale: &self.ui.locale,
                unit: unit_display,
            },
        );
        if matches!(
            panel.command,
            crate::cut::cut_ruler::SectionPanelCommand::Close
        ) {
            self.cancel_bridge_split_with(crate::i18n::message_id!("bridge-canceled"));
            return true;
        }
        if panel.viewport_needs_render {
            self.render.invalidation.overlay_tools_changed();
            ctx.request_repaint();
        }
        panel.consumed_pointer
    }

    fn show_bridge_split_panel(
        &self,
        ctx: &egui::Context,
        viewport_rect: egui::Rect,
    ) -> Option<BridgeSplitPanelAction> {
        show_panel(
            ctx,
            self.scene_key,
            viewport_rect,
            BridgeSplitPanelState {
                mode: self.tools.bridge_split.session().mode(),
                kerf_mm: self.tools.bridge_split.session().kerf_mm(),
                disc_radius_mm: self.tools.bridge_split_disc.radius_mm(),
                can_apply: self.tools.bridge_split.session().can_apply(),
                failure: self.tools.bridge_split.session().failure(),
            },
            &self.ui.locale,
        )
    }

    fn apply_bridge_split_panel_action(
        &mut self,
        action: Option<BridgeSplitPanelAction>,
        scene: &Scene,
        entry: &SceneMesh,
        ctx: &egui::Context,
    ) -> bool {
        match action {
            Some(BridgeSplitPanelAction::SetKerfMm(kerf_mm)) => {
                if self
                    .tools
                    .bridge_split
                    .session_mut()
                    .set_kerf_mm(kerf_mm)
                    .is_some()
                {
                    self.submit_bridge_preview(entry);
                }
            }
            Some(BridgeSplitPanelAction::SetDiscRadiusMm(radius_mm)) => {
                if self.tools.bridge_split_disc.set_radius_mm(radius_mm) {
                    self.sync_bridge_split_pose(entry);
                    self.render.invalidation.overlay_tools_changed();
                    ctx.request_repaint();
                }
            }
            Some(BridgeSplitPanelAction::Apply) => self.apply_bridge_split_preview(scene, ctx),
            Some(BridgeSplitPanelAction::Cancel) => {
                self.cancel_bridge_split_with(crate::i18n::message_id!("bridge-canceled"));
                return true;
            }
            None => {}
        }
        false
    }

    /// Poll the worker for `target`; a new result invalidates the overlay.
    fn poll_bridge_split_target(&mut self, target: Option<BridgeSplitTarget>, ctx: &egui::Context) {
        if self.tools.bridge_split.poll(target) {
            self.render.invalidation.overlay_tools_changed();
            ctx.request_repaint();
        }
    }

    pub(super) fn poll_bridge_split_for_scene(&mut self, ctx: &egui::Context) {
        let target = self
            .document
            .scene
            .as_deref()
            .and_then(|scene| live_bridge_entry(scene, self.tools.bridge_split.session().target()))
            .map(BridgeSplitTarget::capture);
        self.poll_bridge_split_target(target, ctx);
    }

    fn poll_bridge_split_for_entry(&mut self, entry: &SceneMesh, ctx: &egui::Context) {
        self.poll_bridge_split_target(Some(BridgeSplitTarget::capture(entry)), ctx);
    }

    fn submit_bridge_preview(&mut self, entry: &SceneMesh) {
        if self.tools.bridge_split.submit_current_request(entry) {
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("bridge-calculating")),
            );
            self.ui.repaint_ctx.request_repaint();
        }
    }

    fn sync_bridge_split_pose(&mut self, entry: &SceneMesh) {
        let pose = self.tools.bridge_split_disc.pose().map(to_bridge_pose);
        if self.tools.bridge_split_disc.is_planted()
            && let Some(pose) = pose
            && self
                .tools
                .bridge_split
                .session_mut()
                .update_pose(pose)
                .is_some()
        {
            self.submit_bridge_preview(entry);
        } else {
            self.tools.bridge_split.session_mut().set_follow_pose(pose);
        }
    }

    fn consume_bridge_split_escape(&self, ctx: &egui::Context) -> bool {
        !self.ui.modal_dialog_open()
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    }

    fn build_bridge_split_frame(
        &mut self,
        ctx: &egui::Context,
        frame_context: &BridgeFrameContext<'_>,
    ) -> (CutFrameInput, f32) {
        let BridgeFrameContext {
            camera,
            scene,
            entry,
            viewport_rect,
        } = frame_context;
        // The gizmo paint pass uses the same avoid rect, so a gizmo click never
        // moves or grabs the disc.
        let super::cut_view::ViewportPointer {
            pointer,
            over_section_panel,
            over_viewport,
        } = self.viewport_pointer(
            ctx,
            *viewport_rect,
            self.tools.bridge_split_section.slice_visible(),
        );
        let pointer = pointer.filter(|_| self.input_allowed);
        let over_viewport = over_viewport && self.input_allowed;
        let ctrl = ctx.input(|input| input.modifiers.command);
        let (wheel_notches, panel_zoom_notches) = if self.input_allowed {
            super::disc_frame::section_panel_wheel(ctx, over_section_panel, ctrl)
        } else {
            (0.0, 0.0)
        };
        let super::disc_frame::DiscViewGeometry {
            eye,
            view_dir,
            camera_up,
            camera_right,
            ray_origin,
        } = super::disc_frame::disc_view_geometry(camera, *viewport_rect, pointer);
        let surface_hit = (!self.tools.bridge_split_disc.is_planted() && over_viewport)
            .then(|| {
                pointer.and_then(|point| {
                    bridge_surface_sample(camera, *viewport_rect, point, scene, entry.id())
                })
            })
            .flatten();
        let (disc_center_screen, disc_radius_screen) = super::disc_frame::disc_screen_placement(
            camera,
            *viewport_rect,
            self.tools.bridge_split_disc.pose(),
        );
        let frame = CutFrameInput {
            pointer,
            over_viewport,
            primary_pressed: self.input_allowed
                && ctx.input(|input| input.pointer.button_pressed(egui::PointerButton::Primary)),
            primary_down: self.input_allowed
                && ctx.input(|input| input.pointer.button_down(egui::PointerButton::Primary)),
            keys: crate::cut::cut_manipulator::CutKeys::new(ctrl, false, false),
            wheel_notches,
            eye,
            view_dir,
            camera_right,
            camera_up,
            ray_origin,
            surface_hit,
            disc_center_screen,
            disc_radius_screen,
        };
        (frame, panel_zoom_notches)
    }

    fn apply_bridge_split_preview(&mut self, scene: &Scene, ctx: &egui::Context) {
        let Some(preview) = self.tools.bridge_split.session().preview().cloned() else {
            return;
        };
        let parts_left_open = !preview.result.report.parts_closed;
        let Some(entry) = live_bridge_entry(scene, Some(preview.guard.target)) else {
            self.cancel_bridge_split_with(crate::i18n::message_id!("bridge-canceled-changed"));
            return;
        };
        let Some(token) = self.document.edit_mode.begin_scene_edit(
            scene,
            entry.id(),
            EditModeCommand::BridgeSplit,
        ) else {
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("bridge-unavailable")),
            );
            return;
        };
        let applied = apply_preview_to_scene(scene, preview.guard.target, &preview.result);
        let Ok(applied) = applied else {
            let finish = self.document.edit_mode.finish_edit_noop(token);
            if finish != BusyFinish::Applied {
                tracing::warn!(?finish, "bridge split noop finish did not apply");
            }
            self.cancel_bridge_split_with(crate::i18n::message_id!("bridge-preview-stale"));
            return;
        };
        if self
            .document
            .edit_mode
            .finish_scene_edit_success(token, &applied.scene)
            != BusyFinish::Applied
        {
            self.scene_ui.status_message = Some(
                self.ui
                    .locale
                    .tr(crate::i18n::message_id!("bridge-not-applied")),
            );
            return;
        }
        let undoable = self.document.edit_mode.last_edit_undoable();
        let source_layer_id = applied.source_layer_id;
        let part_b_layer_id = applied.part_b_layer_id;
        self.commit_structural_scene(Some(scene), applied.scene, ctx);
        self.document.mark_mesh_edits_unsaved(source_layer_id);
        self.document.mark_mesh_edits_unsaved(part_b_layer_id);
        self.teardown_bridge_split();
        self.scene_ui.status_message = Some(if parts_left_open {
            self.ui
                .locale
                .tr(crate::i18n::message_id!("bridge-complete-surface"))
        } else if undoable {
            self.ui
                .locale
                .tr(crate::i18n::message_id!("bridge-complete"))
        } else {
            self.ui
                .locale
                .tr(crate::i18n::message_id!("bridge-complete-locked"))
        });
        ctx.request_repaint();
    }

    /// Cancel the split session with the catalog message `id` as its status.
    fn cancel_bridge_split_with(&mut self, id: crate::i18n::MessageId) {
        let message = self.ui.locale.tr(id);
        self.cancel_bridge_split(&message);
    }

    /// Cancel the split session and reset the disc and Section view.
    pub(super) fn teardown_bridge_split(&mut self) {
        self.tools.bridge_split.cancel();
        self.tools.bridge_split_disc.disarm();
        self.tools.bridge_split_section.reset();
    }

    pub(super) fn cancel_bridge_split(&mut self, message: &str) {
        self.teardown_bridge_split();
        self.document.mesh_selection_drag = None;
        self.scene_ui.status_message = Some(message.to_string());
        self.render.invalidation.overlay_tools_changed();
        self.ui.repaint_ctx.request_repaint();
    }
}

fn live_bridge_entry(scene: &Scene, target: Option<BridgeSplitTarget>) -> Option<&SceneMesh> {
    let target = target?;
    let entry = scene
        .meshes()
        .iter()
        .find(|entry| entry.id() == target.layer_id)?;
    (entry.visible
        && !entry.mesh.is_point_cloud()
        && entry.mesh.triangle_count() > 0
        && BridgeSplitTarget::capture(entry) == target)
        .then_some(entry)
}

fn bridge_surface_sample(
    camera: &Camera,
    viewport_rect: egui::Rect,
    pointer: egui::Pos2,
    scene: &Scene,
    layer_id: SceneMeshId,
) -> Option<SurfaceSample> {
    // Skip picking until the warm BVH build finishes; a cold pick would block
    // this thread.
    if !scene
        .meshes()
        .iter()
        .find(|entry| entry.id() == layer_id)
        .is_some_and(|entry| entry.mesh.bvh_is_ready())
    {
        return None;
    }
    let (origin, direction) = viewport_ray(camera, viewport_rect, pointer)?;
    let hit = scene.pick_layer_ray_hit(origin, direction, layer_id)?;
    let entry = scene.meshes().get(hit.layer_index)?;
    let normal = super::disc_frame::triangle_world_normal(entry, hit.triangle_index)?;
    Some(SurfaceSample {
        point: hit.point,
        normal,
        arch_frame: super::disc_frame::world_arch_frame(entry),
    })
}

fn to_bridge_pose(
    pose: crate::cut::cut_manipulator::DiscPose,
) -> crate::bridge_split::BridgeSplitPose {
    crate::bridge_split::BridgeSplitPose {
        center: pose.center,
        normal: pose.plane_normal,
        radius_mm: pose.radius_mm,
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        reason = "Bridge Split tests assert fixture setup and expected session states."
    )]
    use super::*;
    use crate::align::state::AlignDrag;
    use crate::app::app_test_support::{named_scene, test_app};
    use crate::cut::cut_manipulator::DiscPose;
    use glam::{Affine3A, Vec3};
    use std::sync::Arc;

    #[test]
    fn bridge_size_control_changes_the_remembered_radius_before_placement() {
        let mut app = test_app("bridge-radius-control");
        let scene = named_scene("jaw", 0.0);
        let entry = &scene.meshes()[0];
        app.workspace.scenes[0].tools.bridge_split.start(entry);
        app.workspace.scenes[0]
            .tools
            .bridge_split_disc
            .arm_with_radius(12.0);
        let ctx = egui::Context::default();
        let mut context = app.active_context().expect("live scene");
        context.apply_bridge_split_panel_action(
            Some(BridgeSplitPanelAction::SetDiscRadiusMm(6.0)),
            &scene,
            entry,
            &ctx,
        );
        assert_eq!(
            context.tools.bridge_split_disc.radius_mm().to_bits(),
            6.0_f32.to_bits()
        );
        assert!(context.tools.bridge_split_disc.pose().is_none());
        assert_eq!(
            context.tools.bridge_split.session().mode(),
            BridgeSplitMode::Following
        );
        assert_eq!(context.document.edit_mode.undo_len(), 0);
    }

    #[test]
    fn bridge_section_close_cancels_the_separator_without_editing_the_scene() {
        let mut app = test_app("bridge-section-close");
        let scene = Arc::new(named_scene("jaw", 0.0));
        let source = scene.meshes()[0].mesh.clone();
        let entry = &scene.meshes()[0];
        app.workspace.scenes[0].document.scene = Some(scene.clone());
        app.workspace.scenes[0].tools.bridge_split.start(entry);
        app.workspace.scenes[0].tools.bridge_split_disc.arm();
        app.workspace.scenes[0].tools.bridge_split_disc.plant_pose(
            DiscPose {
                center: Vec3::ZERO,
                plane_normal: Vec3::Z,
                radius_mm: 4.0,
            },
            true,
        );
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 820.0));
        let panel = crate::cut::cut_ruler::section_panel_rect(viewport).expect("panel fits");
        let close = egui::pos2(panel.right() - 18.0, panel.top() + 16.0);
        let camera = Camera::default();
        let frame_context = BridgeFrameContext {
            camera: &camera,
            scene: &scene,
            entry,
            viewport_rect: viewport,
        };
        let ctx = egui::Context::default();
        for pressed in [None, Some(true), Some(false)] {
            let mut events = vec![egui::Event::PointerMoved(close)];
            if let Some(pressed) = pressed {
                events.push(egui::Event::PointerButton {
                    pos: close,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(viewport),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let mut context = app.active_context().expect("live scene");
                    let (frame, _) = context.build_bridge_split_frame(&ctx, &frame_context);
                    context.show_bridge_split_section(BridgeSectionInput {
                        ui,
                        ctx: &ctx,
                        frame_context: &frame_context,
                        frame: &frame,
                        panel_zoom_notches: 0.0,
                    });
                },
            )
            .drop_without_applying_deltas();
        }
        assert_eq!(
            app.workspace.scenes[0].tools.bridge_split.session().mode(),
            BridgeSplitMode::Off
        );
        assert!(!app.workspace.scenes[0].tools.bridge_split_disc.is_active());
        assert!(
            !app.workspace.scenes[0]
                .tools
                .bridge_split_section
                .slice_visible()
        );
        assert!(Arc::ptr_eq(
            &app.workspace.scenes[0]
                .document
                .scene
                .as_ref()
                .expect("scene")
                .meshes()[0]
                .mesh,
            &source
        ));
        assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 0);
    }

    #[test]
    fn align_and_bridge_split_take_exclusive_turns() {
        let mut app = test_app("align-bridge-tool-exclusivity");
        let scene = named_scene("jaw", 0.0);
        let layer_id = scene.meshes()[0].id();
        app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
        let ctx = app.ui.repaint_ctx.clone();

        app.active_context()
            .expect("live test scene")
            .arm_align_tool(&ctx);
        assert!(app.workspace.scenes[0].tools.align.tool.is_armed());
        let start = app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()[0]
            .transform;
        app.workspace.scenes[0].tools.align.drag = Some(AlignDrag {
            layer: layer_id,
            start,
            grab_local: Vec3::new(0.25, 0.25, 0.0),
        });
        app.active_context()
            .expect("live test scene")
            .nudge_align_layer(
                layer_id,
                Affine3A::from_translation(Vec3::new(2.0, -1.0, 0.5)),
            );
        let aligned_pose = app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()[0]
            .transform;
        assert_ne!(aligned_pose, start);

        let live_scene = app.workspace.scenes[0]
            .document
            .scene
            .clone()
            .expect("scene");
        app.active_context()
            .expect("live test scene")
            .begin_bridge_split_from_layer(&live_scene, layer_id);
        assert!(!app.workspace.scenes[0].tools.align.tool.is_armed());
        assert_eq!(
            app.workspace.scenes[0]
                .document
                .scene
                .as_ref()
                .expect("scene")
                .meshes()[0]
                .transform,
            aligned_pose,
            "switching tools keeps the Align pose"
        );
        assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 1);
        assert_ne!(
            app.workspace.scenes[0].tools.bridge_split.session().mode(),
            BridgeSplitMode::Off
        );

        app.active_context()
            .expect("live test scene")
            .arm_align_tool(&ctx);
        assert!(app.workspace.scenes[0].tools.align.tool.is_armed());
        assert_eq!(
            app.workspace.scenes[0].tools.bridge_split.session().mode(),
            BridgeSplitMode::Off,
            "arming Align discards the other tool's preview and active session"
        );
        assert_eq!(
            app.workspace.scenes[0]
                .document
                .scene
                .as_ref()
                .expect("scene")
                .meshes()[0]
                .transform,
            aligned_pose,
            "arming Align does not alter the pose Bridge Split left behind"
        );
    }
}
