//! Ruler and thickness measurement input and overlay handling. A thickness
//! probe may drive the passive Cut View.

use eframe::egui;
use occluview_core::{Camera, Scene, ScenePickHit};

use crate::cut::cut_geometry::camera_keep_side;
use crate::cut::cut_ruler::section_panel_contains;
use crate::cut::probe_section;
use crate::i18n::message_id;
use crate::measure::overlay;
use crate::measure::format;
use crate::measure::tool::{MeasureMode, ThicknessProbe, ThicknessReading};
use crate::measure::wall_probe;

use super::{pick_scene_hit, SceneContext};

impl SceneContext<'_> {
    /// Advance the armed measure tool one frame; returns whether the pointer
    /// was consumed. Camera drags fall through; a drag that grabs a ruler
    /// anchor is consumed.
    pub(super) fn show_measure_tool_overlay(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        suppress_click: bool,
        ctx: &egui::Context,
    ) -> bool {
        if !self.tools.measure.is_active() {
            return false;
        }
        // An edit session, an interactive cut, a closed scene, or a missing camera
        // blocks the tool. A probe-linked cut is passive and coexists.
        if self.document.edit_mode.has_active_session()
            || (self.tools.cut_view.is_active() && !self.tools.cut_view.is_probe_linked())
            || self.document.scene.is_none()
            || self.render.camera.is_none()
        {
            self.tools.measure.disarm();
            ctx.request_repaint();
            return false;
        }
        // Esc exits the tool unless a modal dialog or popup is open.
        if !self.ui.modal_dialog_open()
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.disarm_measure_and_probe_cut();
            ctx.request_repaint();
            return false;
        }
        // Align Scans takes the viewport: disarm the measure tool.
        if self.align_active() {
            self.tools.measure.disarm();
            return false;
        }
        let viewport_rect = response.rect;
        self.show_ruler_options(ctx, viewport_rect);
        let consumed = self.handle_measure_pointer(response, suppress_click, ctx);
        let hover = ctx
            .input(|input| input.pointer.hover_pos())
            .filter(|pos| self.pointer_on_bare_viewport(ctx, viewport_rect, *pos));
        if let Some(pointer) = hover {
            let over_anchor = self.tools.measure.mode() == Some(MeasureMode::Ruler)
                && self.render.camera.is_some_and(|camera| {
                    overlay::ruler_anchor_at(
                        &camera,
                        viewport_rect,
                        &self.tools.measure,
                        pointer,
                    )
                    .is_some()
                });
            ctx.set_cursor_icon(if over_anchor {
                egui::CursorIcon::Grab
            } else {
                egui::CursorIcon::Crosshair
            });
        }
        if let Some(camera) = self.render.camera {
            overlay::paint_measurements(
                ui.painter(),
                &camera,
                viewport_rect,
                &self.tools.measure,
                self.persistence.settings.unit_display,
                hover,
                self.ruler_line_angle(ctx),
                &self.ui.locale,
            );
        }
        consumed
    }

    /// Disarm the measure tool and close the cut view its probe opened.
    pub(super) fn disarm_measure_and_probe_cut(&mut self) {
        self.tools.measure.disarm();
        self.close_probe_linked_cut_view();
    }

    /// Close the probe-linked Cut View; returns whether one was closed.
    fn close_probe_linked_cut_view(&mut self) -> bool {
        if !self.tools.cut_view.is_probe_linked() {
            return false;
        }
        self.tools.cut_view.disable();
        self.render.invalidation.overlay_tools_changed();
        true
    }

    /// Whether `pos` is over the bare 3D viewport, not over tool chrome.
    pub(super) fn pointer_on_bare_viewport(
        &self,
        ctx: &egui::Context,
        viewport_rect: egui::Rect,
        pos: egui::Pos2,
    ) -> bool {
        if !viewport_rect.contains(pos) {
            return false;
        }
        // A cut view reserves the Section panel area, probe-linked or not.
        if self.tools.cut_view.is_active()
            && section_panel_contains(viewport_rect, pos)
        {
            return false;
        }
        if self.layers_panel_rect(ctx, viewport_rect).contains(pos) {
            return false;
        }
        if (self.tools.contacts.is_open()
            && self.scene_contact_bar_rect(ctx, viewport_rect).contains(pos))
            || super::contact::occupied_contact_bar_rect(ctx, self.scene_key)
                .is_some_and(|rect| rect.contains(pos))
            || super::contact::occupied_contact_details_rect(ctx, self.scene_key)
                .is_some_and(|rect| rect.contains(pos))
        {
            return false;
        }
        ctx.layer_id_at(pos)
            .is_none_or(|layer| layer.order == egui::Order::Background)
    }

    fn handle_measure_pointer(
        &mut self,
        response: &egui::Response,
        suppress_click: bool,
        ctx: &egui::Context,
    ) -> bool {
        if !self.input_allowed {
            return false;
        }
        let Some(pointer) = response
            .interact_pointer_pos()
            .or_else(|| ctx.input(|input| input.pointer.hover_pos()))
        else {
            return false;
        };
        if self.tools.measure.dragged_ruler_anchor().is_some() {
            self.continue_ruler_drag(response, pointer, ctx);
            return true;
        }
        if !self.pointer_on_bare_viewport(ctx, response.rect, pointer) {
            return false;
        }
        if self.tools.measure.mode() == Some(MeasureMode::Ruler)
            && ctx.input(|input| input.pointer.button_pressed(egui::PointerButton::Primary))
        {
            if let Some(camera) = self.render.camera {
                if let Some(anchor) = overlay::ruler_anchor_at(
                    &camera,
                    response.rect,
                    &self.tools.measure,
                    pointer,
                ) {
                    if self.tools.measure.begin_ruler_drag(anchor) {
                        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                        return true;
                    }
                }
            }
        }
        if response.secondary_clicked() {
            // Only a stationary right-click clears; any motion during the press is
            // a camera gesture.
            if self.scene_ui.viewport_secondary_gesture_moved_since_press {
                return false;
            }
            let cleared_anything = self.tools.measure.clear_measurements();
            if cleared_anything {
                self.scene_ui.status_message = Some(
                    self.ui
                        .locale
                        .tr(message_id!("measure-cleared")),
                );
            }
            // Clearing the measurement also closes the cut view it drove.
            let probe_linked = self.close_probe_linked_cut_view();
            ctx.request_repaint();
            // An unused right-click falls through to the shared scene menu.
            return cleared_anything || probe_linked;
        }
        if suppress_click || !response.clicked_by(egui::PointerButton::Primary) {
            return false;
        }
        let Some((camera, scene)) = self.render.camera.zip(self.document.scene.clone()) else {
            return false;
        };
        // A click on a drawn ruler line ends the ruler before any mesh under it.
        if self.tools.measure.mode() == Some(MeasureMode::Ruler) {
            if let Some((base, placement)) = overlay::ruler_line_target(
                &camera,
                response.rect,
                &self.tools.measure,
                pointer,
                self.ruler_line_angle(ctx),
            ) {
                if self.tools.measure.place_on_line(base, placement).is_some() {
                    self.report_ruler(self.tools.measure.ruler_count() - 1);
                    ctx.request_repaint();
                    return true;
                }
            }
        }
        if let Some(hit) = pick_scene_hit(&camera, response.rect, pointer, &scene) {
            self.apply_measure_click(&scene, hit);
            ctx.request_repaint();
        }
        // Even an off-mesh click belongs to the armed tool.
        true
    }

    /// One frame of a ruler-end drag: past the click tolerance the end follows
    /// the surface, or another ruler's line using `ruler_line_angle`. Release ends it.
    fn continue_ruler_drag(
        &mut self,
        response: &egui::Response,
        pointer: egui::Pos2,
        ctx: &egui::Context,
    ) {
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        let primary_down =
            ctx.input(|input| input.pointer.button_down(egui::PointerButton::Primary));
        if !primary_down {
            self.tools.measure.end_ruler_drag();
            ctx.request_repaint();
            return;
        }
        let click_tolerance = ctx.options(|options| options.input_options.max_click_dist);
        let moved_past_click = ctx.input(|input| {
            input
                .pointer
                .press_origin()
                .is_some_and(|origin| origin.distance(pointer) > click_tolerance)
        });
        if !response.rect.contains(pointer)
            || !self.tools.measure.ruler_drag_follows(moved_past_click)
        {
            return;
        }
        let Some(camera) = self.render.camera else {
            return;
        };
        let Some(anchor) = self.tools.measure.dragged_ruler_anchor() else {
            return;
        };
        let moved = if let Some(base) = self.tools.measure.dragged_line_end_base() {
            let angle = self.ruler_line_angle(ctx);
            self.tools
                .measure
                .ruler_segment(base)
                .and_then(|base| {
                    overlay::line_placement(&camera, response.rect, &base, pointer, angle)
                })
                .and_then(|placement| self.tools.measure.update_line_end_drag(placement))
        } else {
            let Some(scene) = self.document.scene.clone() else {
                return;
            };
            pick_scene_hit(&camera, response.rect, pointer, &scene)
                .and_then(|hit| self.tools.measure.update_ruler_drag(hit.point))
        };
        if moved.is_some() {
            self.report_ruler(anchor.ruler_index);
            ctx.request_repaint();
        }
    }

    fn apply_measure_click(&mut self, scene: &Scene, hit: ScenePickHit) {
        match self.tools.measure.mode() {
            Some(MeasureMode::Ruler) => {
                if self.tools.measure.place_ruler_point(hit.point).is_some() {
                    self.report_ruler(self.tools.measure.ruler_count() - 1);
                }
            }
            Some(MeasureMode::Thickness) => self.apply_thickness_probe(scene, hit),
            None => {}
        }
    }

    fn report_ruler(&mut self, ruler_index: usize) {
        let Some(ruler) = self.tools.measure.ruler_segment(ruler_index) else {
            return;
        };
        let number_format = self.ui.locale.number_format();
        let length = format::format_length(
            ruler.distance_mm(),
            self.persistence.settings.unit_display,
            number_format,
        );
        let message = match ruler.foot {
            Some(foot) if foot.perpendicular => self.ui.locale.tr_with(
                message_id!("measure-perpendicular"),
                &[("len", length.as_str())],
            ),
            Some(foot) if foot.angle_deg.is_some() => {
                let angle = foot.angle_deg.map_or_else(String::new, |degrees| {
                    format::format_angle(degrees, number_format)
                });
                self.ui.locale.tr_with(
                    message_id!("measure-to-line"),
                    &[("len", length.as_str()), ("angle", angle.as_str())],
                )
            }
            _ => self.ui.locale.tr_with(
                message_id!("measure-distance"),
                &[("len", length.as_str())],
            ),
        };
        self.scene_ui.status_message = Some(message);
    }

    fn apply_thickness_probe(&mut self, scene: &Scene, hit: ScenePickHit) {
        let Some(entry) = scene.meshes().get(hit.layer_index) else {
            return;
        };
        if entry.id() != hit.layer_id {
            return;
        }
        match wall_probe::probe_wall_thickness(entry, hit.triangle_index, hit.point) {
            Some(probe) => {
                self.scene_ui.status_message = Some(match probe.reading {
                    ThicknessReading::Wall { thickness_mm, .. } => self.ui.locale.tr_with(
                        message_id!("measure-thickness"),
                        &[(
                            "len",
                            format::format_length(
                                f64::from(thickness_mm),
                                self.persistence.settings.unit_display,
                                self.ui.locale.number_format(),
                            )
                            .as_str(),
                        )],
                    ),
                    ThicknessReading::Open => self
                        .ui
                        .locale
                        .tr(message_id!("measure-open-wall")),
                });
                self.tools.measure.set_probe(probe);
                // Wall readings also open the Cut View at this cross-section.
                self.drive_probe_cut_view(scene, &probe);
            }
            None => {
                self.scene_ui.status_message = Some(
                    self.ui
                        .locale
                        .tr(message_id!("measure-cannot-probe")),
                );
            }
        }
    }

    /// Open or re-aim the probe-linked Cut View from a thickness reading. A
    /// `Wall` with a buildable plane plants a disc through the chord; any other
    /// outcome closes a view planted earlier.
    fn drive_probe_cut_view(&mut self, scene: &Scene, probe: &ThicknessProbe) {
        let planned = if let ThicknessReading::Wall { exit, thickness_mm } = probe.reading {
            let scale_hint = scene.bbox().half_diagonal();
            probe_section::disc_pose_through_chord(probe.entry, exit, scale_hint)
                .map(|pose| (pose, exit, thickness_mm))
        } else {
            None
        };
        match planned {
            Some((pose, exit, thickness_mm)) => {
                let eye = self
                    .render
                    .camera
                    .map_or(pose.center + pose.plane_normal, Camera::eye);
                let keep_positive = camera_keep_side(&pose, eye);
                let seed = probe_section::SliceProbe {
                    entry: probe.entry,
                    exit,
                    thickness_mm,
                };
                self.tools
                    .cut_view
                    .plant_from_probe(pose, keep_positive, seed);
                self.render.invalidation.overlay_tools_changed();
            }
            None => {
                self.close_probe_linked_cut_view();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use eframe::egui;
    use glam::Vec3;
    use occluview_core::{Camera, CameraProjection};

    use super::*;
    use crate::app::app_test_support::{named_scene, test_app};
    use crate::app_settings::RulerLineAngle;
    use crate::measure::ruler::LinePlacement;
    use crate::measure::tool::{RulerAnchorRef, RulerEndpoint};
    use crate::viewer::project_world_to_viewport;

    fn camera() -> Camera {
        Camera {
            target: Vec3::ZERO,
            orbit_pivot: Vec3::ZERO,
            distance: 100.0,
            yaw: 0.4,
            pitch: 0.2,
            orientation: None,
            projection: CameraProjection::Orthographic,
            orthographic_height: 80.0,
            fovy: 45.0_f32.to_radians(),
            near: 0.1,
            far: 10_000.0,
        }
    }

    #[test]
    fn dragged_line_end_uses_the_configured_line_angle() {
        let viewport =
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 480.0));
        for (setting, modifiers, expected_end, tolerance) in [
            (
                RulerLineAngle::Perpendicular,
                egui::Modifiers::NONE,
                Vec3::new(3.0, 0.0, 0.0),
                1.0e-4,
            ),
            (
                RulerLineAngle::Free,
                egui::Modifiers::NONE,
                Vec3::new(7.0, 0.0, 0.0),
                1.0e-3,
            ),
            (
                RulerLineAngle::Free,
                egui::Modifiers::SHIFT,
                Vec3::new(3.0, 0.0, 0.0),
                1.0e-4,
            ),
        ] {
            let mut app = test_app("dragged-line-end-angle");
            app.workspace.scenes[0].document.scene = Some(Arc::new(named_scene("jaw", 0.0)));
            let camera = camera();
            app.workspace.scenes[0].render.camera = Some(camera);
            app.persistence.settings.ruler_line_angle = setting;
            let press_at = project_world_to_viewport(&camera, viewport, Vec3::new(3.0, 0.0, 0.0))
                .expect("ruler end projects")
                .0;
            let target = project_world_to_viewport(&camera, viewport, Vec3::new(7.0, 0.0, 0.0))
                .expect("target projects")
                .0;
            let ctx = egui::Context::default();
            let mut scene = app.active_context().expect("scene");
            scene.tools.measure.arm(MeasureMode::Ruler);
            scene.tools.measure.place_ruler_point(Vec3::ZERO);
            scene
                .tools
                .measure
                .place_ruler_point(Vec3::new(10.0, 0.0, 0.0));
            scene
                .tools
                .measure
                .place_ruler_point(Vec3::new(3.0, 4.0, 0.0));
            scene
                .tools
                .measure
                .place_on_line(0, LinePlacement::Perpendicular)
                .expect("second ruler ends on the base line");
            assert!(scene.tools.measure.begin_ruler_drag(RulerAnchorRef {
                ruler_index: 1,
                endpoint: RulerEndpoint::B,
            }));
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(viewport),
                    events: vec![
                        egui::Event::ModifiersChanged(modifiers),
                        egui::Event::PointerMoved(press_at),
                        egui::Event::PointerButton {
                            pos: press_at,
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            modifiers,
                        },
                    ],
                    ..Default::default()
                },
                |ui| {
                    let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
                    scene.continue_ruler_drag(&response, press_at, ui.ctx());
                },
            )
            .drop_without_applying_deltas();
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(viewport),
                    events: vec![
                        egui::Event::ModifiersChanged(modifiers),
                        egui::Event::PointerMoved(target),
                    ],
                    ..Default::default()
                },
                |ui| {
                    let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
                    scene.continue_ruler_drag(&response, target, ui.ctx());
                },
            )
            .drop_without_applying_deltas();
            let end = scene
                .tools
                .measure
                .ruler_segment(1)
                .expect("second ruler")
                .b;
            assert!(
                (end - expected_end).length() < tolerance,
                "{setting:?} with {modifiers:?}: end {end:?}"
            );
        }
    }

    #[test]
    fn pointer_over_the_contact_bar_is_not_bare_viewport() {
        let mut app = test_app("measure-contact-bar");
        let model = named_scene("jaw", 0.0);
        let layer_id = model.meshes()[0].id();
        app.workspace.scenes[0].document.scene = Some(Arc::new(model));
        let ctx = egui::Context::default();
        let viewport =
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 480.0));
        let mut scene = app.active_context().expect("scene");
        scene.tools.contacts.open(crate::contact::state::ContactPair {
            subject: layer_id,
            antagonist: layer_id,
        });
        let bar = scene.scene_contact_bar_rect(&ctx, viewport);
        assert!(!scene.pointer_on_bare_viewport(&ctx, viewport, bar.center()));
        assert!(scene.pointer_on_bare_viewport(
            &ctx,
            viewport,
            egui::pos2(viewport.max.x - 16.0, viewport.max.y - 16.0)
        ));
    }
}
