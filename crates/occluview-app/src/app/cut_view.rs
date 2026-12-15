//! Cut View overlay, pointer arbitration shared by the disc tools, and the shared section-plane lookup.

use eframe::egui;

use super::disc_frame::{contour_tint, triangle_world_normal, world_arch_frame};
use super::{pick_scene_hit, CutTool, Scene, SceneContext};
use crate::cut::cut_manipulator::{CutCursor, CutFrameInput, SurfaceSample};
use crate::cut::cut_overlay;
use crate::cut::section_view::SectionMainView;
use crate::measure::format;
use crate::measure::tool::{ThicknessProbe, ThicknessReading};
use glam::Vec3;
use occluview_mesh_edit::scene::SceneSection;
use std::sync::Arc;

/// Wheel travel (screen px) per disc-radius notch in cut mode.
pub(super) const CUT_WHEEL_PX_PER_NOTCH: f32 = 50.0;

/// Sample the follow disc's surface: hit point, world normal, and arch frame.
fn surface_sample(
    camera: &occluview_core::Camera,
    viewport_rect: egui::Rect,
    pointer: egui::Pos2,
    scene: &Scene,
) -> Option<SurfaceSample> {
    let hit = pick_scene_hit(camera, viewport_rect, pointer, scene)?;
    let entry = scene.meshes().get(hit.layer_index)?;
    if entry.id() != hit.layer_id {
        return None;
    }
    let normal = triangle_world_normal(entry, hit.triangle_index).unwrap_or(Vec3::Y);
    Some(SurfaceSample {
        point: hit.point,
        normal,
        arch_frame: world_arch_frame(entry),
    })
}

/// Who owns the pointer this frame: the bare viewport, or egui chrome over it.
pub(super) struct ViewportPointer {
    /// Pointer position used for this frame's hit tests.
    pub(super) pointer: Option<egui::Pos2>,
    /// Over the docked Section panel, which owns its own wheel.
    pub(super) over_section_panel: bool,
    /// Bare viewport: inside the rect and under no egui chrome.
    pub(super) over_viewport: bool,
}

impl SceneContext<'_> {
    /// Resolve pointer ownership shared by both disc tools.
    pub(super) fn viewport_pointer(
        &self,
        ctx: &egui::Context,
        viewport_rect: egui::Rect,
        slice_visible: bool,
    ) -> ViewportPointer {
        let pointer = ctx.input(|input| input.pointer.hover_pos());
        self.viewport_pointer_at(ctx, viewport_rect, slice_visible, pointer)
    }

    /// True when a press at `point` lands on the bare viewport rather than egui chrome; false when there is no document scene.
    pub(super) fn viewport_press_owned(
        &self,
        ctx: &egui::Context,
        response: &egui::Response,
        point: egui::Pos2,
    ) -> bool {
        if self.document.scene.is_none() {
            return false;
        }
        if ctx
            .layer_id_at(point)
            .is_some_and(|layer| layer != response.layer_id)
        {
            return false;
        }
        self.viewport_pointer_at(
            ctx,
            response.rect,
            self.active_section_panel_rect(response.rect).is_some(),
            Some(point),
        )
        .over_viewport
    }

    fn viewport_pointer_at(
        &self,
        ctx: &egui::Context,
        viewport_rect: egui::Rect,
        slice_visible: bool,
        pointer: Option<egui::Pos2>,
    ) -> ViewportPointer {
        let over_rect = pointer.is_some_and(|point| viewport_rect.contains(point));
        // The layers panel paints on Background, so it needs an explicit rect test.
        let layers_rect = self.layers_panel_rect(ctx, viewport_rect);
        let over_section_panel = slice_visible
            && pointer.is_some_and(|point| {
                crate::cut::cut_ruler::section_panel_contains(viewport_rect, point)
            });
        let gizmo_hidden = self.axis_gizmo_is_hidden();
        let gizmo_avoid = if gizmo_hidden {
            None
        } else {
            self.active_section_panel_rect(viewport_rect)
        };
        let over_gizmo = !gizmo_hidden
            && pointer.is_some_and(|point| {
                crate::viewer::axis_gizmo::axis_gizmo_footprint_for(viewport_rect, gizmo_avoid)
                    .contains(point)
            });
        let over_egui = pointer.is_some_and(|point| {
            layers_rect.contains(point)
                // The contact bar paints on Background, so it needs a rect test.
                || (self.tools.contacts.is_open()
                    && self.scene_contact_bar_rect(ctx, viewport_rect)
                    .contains(point))
                || super::contact::occupied_contact_bar_rect(ctx, self.scene_key)
                    .is_some_and(|rect| rect.contains(point))
                || super::contact::occupied_contact_details_rect(ctx, self.scene_key)
                    .is_some_and(|rect| rect.contains(point))
                || ctx
                    .layer_id_at(point)
                    .is_some_and(|layer| layer.order != egui::Order::Background)
        }) || over_section_panel
            || over_gizmo;
        ViewportPointer {
            pointer,
            over_section_panel,
            over_viewport: over_rect && !over_egui,
        }
    }

    pub(in crate::app) fn active_section_panel_rect(
        &self,
        viewport_rect: egui::Rect,
    ) -> Option<egui::Rect> {
        let visible = if self.tools.bridge_split_active() {
            self.tools.bridge_split_section.slice_visible()
        } else {
            self.tools.cut_view.is_active() && self.tools.cut_view.slice_visible()
        };
        visible.then(|| crate::cut::cut_ruler::section_panel_rect(viewport_rect))?
    }

    pub(in crate::app) fn axis_gizmo_is_hidden(&self) -> bool {
        self.tools.cut_view.is_active() && self.tools.cut_view.slice_visible()
    }
}

impl SceneContext<'_> {
    /// Consume a cut-view render request and render the offscreen slice when active, in Mesh mode and renderable.
    fn maybe_render_cut_view(&mut self, ctx: &egui::Context) {
        // `take_needs_render` always clears the flag; the offscreen slice runs only
        // in Mesh mode.
        if self.tools.cut_view.take_needs_render()
            && self.tools.cut_view.is_active()
            && self.tools.cut_view.wants_offscreen_slice()
            && self.can_render_cut_view()
        {
            self.render_cut_now(ctx);
            ctx.request_repaint();
        }
    }

    /// Draw the Cut View overlay and return true when it consumed this frame's pointer input.
    pub(super) fn show_cut_tool_overlay(
        &mut self,
        ui: &mut egui::Ui,
        viewport_rect: egui::Rect,
        ctx: &egui::Context,
    ) -> bool {
        // A probe-linked cut belongs to the measure tool and closes with it.
        if self.tools.cut_view.is_probe_linked() && !self.tools.measure.is_active() {
            self.tools.cut_view.disable();
            self.render.invalidation.overlay_tools_changed();
            ctx.request_repaint();
            return false;
        }
        let can_cut = self
            .document
            .scene
            .as_ref()
            .is_some_and(|scene| CutTool::can_render_bbox(scene.bbox()));
        if self.tools.cut_view.is_active() && !can_cut {
            self.tools.cut_view.disable();
            self.render.invalidation.overlay_tools_changed();
            ctx.request_repaint();
            return false;
        }
        if !self.tools.cut_view.is_active() {
            return false;
        }
        let Some(camera) = self.render.camera else {
            return false;
        };
        let Some(scene) = self.document.scene.clone() else {
            return false;
        };

        let (update, hover_pos, panel_zoom_notches) = if self.input_allowed
            && !self.ui.modal_dialog_open()
        {
            let (frame, wheel) = self.cut_frame_input(ctx, &camera, &scene, viewport_rect);
            (
                self.tools.cut_view.update(&frame, frame.eye),
                frame.pointer,
                wheel,
            )
        } else {
            (crate::cut::cut_manipulator::CutUpdate::default(), None, 0.0)
        };
        let orientation_changed = self
            .tools
            .cut_view
            .sync_main_view(SectionMainView::from_camera(camera));
        if update.pose_changed
            || update.planted
            || update.unplanted
            || update.exited
            || orientation_changed
        {
            self.render.invalidation.overlay_tools_changed();
            ctx.request_repaint();
        }
        if panel_zoom_notches != 0.0
            && self.tools.cut_view.zoom_slice_at_cursor(
                viewport_rect,
                hover_pos,
                panel_zoom_notches,
            )
        {
            self.render.invalidation.overlay_tools_changed();
            ctx.request_repaint();
        }
        match update.cursor {
            CutCursor::Grab => ctx.set_cursor_icon(egui::CursorIcon::Grab),
            CutCursor::Grabbing => ctx.set_cursor_icon(egui::CursorIcon::Grabbing),
            CutCursor::Default => {}
        }
        if update.exited {
            return false;
        }

        let section = self.cut_section(&scene);
        // One tint per layer, shared by the 3D overlay and the panel's Lines mode.
        let color_for = contour_tint(&scene);
        self.paint_cut_overlay(ui, &camera, viewport_rect, section.as_deref(), &color_for);

        self.maybe_render_cut_view(ctx);
        let panel = self.tools.cut_view.show_section_panel(
            ui,
            viewport_rect,
            section.as_deref(),
            &color_for,
            &self.ui.locale,
        );
        let panel_consumed = panel.consumed_pointer;
        self.apply_cut_section_outcome(panel, ctx);
        update.consumed_pointer || panel_consumed
    }

    /// Paint the section contour and the disc for the current pose.
    fn paint_cut_overlay(
        &self,
        ui: &mut egui::Ui,
        camera: &occluview_core::Camera,
        viewport_rect: egui::Rect,
        section: Option<&SceneSection>,
        color_for: impl Fn(occluview_core::SceneMeshId) -> egui::Color32,
    ) {
        let painter = ui.painter();
        if let Some(section) = section {
            cut_overlay::paint_section_contour(
                painter,
                camera,
                viewport_rect,
                section,
                &color_for,
            );
        }
        if let Some(pose) = self.tools.cut_view.pose() {
            cut_overlay::paint_disc(
                painter,
                camera,
                viewport_rect,
                pose,
                self.tools.cut_view.is_planted(),
            );
        }
    }

    fn apply_cut_section_outcome(
        &mut self,
        panel: crate::cut::cut_tool::CutToolUiOutcome,
        ctx: &egui::Context,
    ) {
        let measure_owned = self.tools.cut_view.is_probe_linked();
        if matches!(
            panel.command,
            crate::cut::cut_ruler::SectionPanelCommand::Close
        ) {
            if measure_owned {
                self.disarm_measure_and_probe_cut();
            } else {
                self.tools.cut_view.disable();
                self.render.invalidation.overlay_tools_changed();
            }
            ctx.request_repaint();
            return;
        }
        if panel.thickness_changed && measure_owned {
            if let Some(probe) = panel.thickness_probe {
                self.tools.measure.set_probe(ThicknessProbe {
                    entry: probe.entry,
                    reading: ThicknessReading::Wall {
                        exit: probe.exit,
                        thickness_mm: probe.thickness_mm,
                    },
                });
                self.scene_ui.status_message = Some(
                    self.ui.locale.tr_with(
                        crate::i18n::message_id!("measure-thickness"),
                        &[(
                            "len",
                            format::format_length(
                                f64::from(probe.thickness_mm),
                                self.persistence.settings.unit_display,
                                self.ui.locale.number_format(),
                            )
                            .as_str(),
                        )],
                    ),
                );
            } else {
                self.tools.measure.clear_probe();
            }
            ctx.request_repaint();
        }
        if panel.viewport_needs_render {
            self.render.invalidation.overlay_tools_changed();
            ctx.request_repaint();
        }
    }

    fn cut_section(&mut self, scene: &Scene) -> Option<Arc<SceneSection>> {
        self.section_for_plane(scene, self.tools.cut_view.section_plane())
    }

    /// Cached section for `plane`, shared by the Cut View and bridge-split panels; `None` when there is no plane.
    pub(super) fn section_for_plane(
        &mut self,
        scene: &Scene,
        plane: Option<occluview_mesh_edit::scene::SectionPlane>,
    ) -> Option<Arc<SceneSection>> {
        plane.map(|plane| self.render.section_cache.get_or_compute(scene, plane))
    }

    /// Sample this frame's input into a cut frame, consuming wheel and Esc/F keys.
    fn cut_frame_input(
        &self,
        ctx: &egui::Context,
        camera: &occluview_core::Camera,
        scene: &Scene,
        viewport_rect: egui::Rect,
    ) -> (CutFrameInput, f32) {
        let raw_pressed = ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
        let primary_down = ctx.input(|i| i.pointer.button_down(egui::PointerButton::Primary));
        let ctrl = ctx.input(|i| i.modifiers.command);
        // The disc owns only the bare viewport; the panel and gizmo need rect tests.
        let ViewportPointer {
            pointer,
            over_section_panel,
            over_viewport,
        } = self.viewport_pointer(
            ctx,
            viewport_rect,
            self.tools.cut_view.slice_visible(),
        );

        // A probe-linked cut is passive: measure owns the pointer and Esc/F.
        let probe_linked = self.tools.cut_view.is_probe_linked();

        // An armed lasso owns primary clicks; follow-mode planting is suppressed.
        let lasso_owns_lmb =
            self.document.edit_mode.lasso_armed() && self.document.edit_mode.has_active_session();
        let plant_suppressed = lasso_owns_lmb && !self.tools.cut_view.is_planted();
        let primary_pressed = raw_pressed && !plant_suppressed && !probe_linked;

        let escape = !probe_linked
            && !self.ui.modal_dialog_open()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let flip = !probe_linked
            && self.tools.cut_view.is_planted()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F));

        // Panel Ctrl+wheel sizes the disc, plain wheel zooms the slice.
        let (wheel_notches, panel_zoom_notches) =
            super::disc_frame::section_panel_wheel(ctx, over_section_panel, ctrl);

        let super::disc_frame::DiscViewGeometry {
            eye,
            view_dir,
            camera_up,
            camera_right,
            ray_origin,
        } = super::disc_frame::disc_view_geometry(camera, viewport_rect, pointer);

        let surface_hit = if self.tools.cut_view.is_planted() || !over_viewport {
            None
        } else {
            pointer.and_then(|p| surface_sample(camera, viewport_rect, p, scene))
        };

        let (disc_center_screen, disc_radius_screen) = super::disc_frame::disc_screen_placement(
            camera,
            viewport_rect,
            self.tools.cut_view.pose(),
        );

        let frame = CutFrameInput {
            pointer,
            over_viewport,
            primary_pressed,
            primary_down,
            ctrl,
            escape,
            flip,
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
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;
    use crate::app::app_test_support::{named_scene, push_named_layer, test_app};
    use crate::layers_overlay;

    #[test]
    fn raw_press_ownership_uses_event_position_instead_of_final_hover() {
        let mut app = test_app("viewport-press-owner");
        app.workspace.scenes[0].document.scene = Some(Arc::new(named_scene("scan", 0.0)));
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events: vec![egui::Event::PointerMoved(screen.center())],
                ..Default::default()
            },
            |ui| {
                let response = ui.allocate_response(ui.available_size(), egui::Sense::drag());
                let layers = layers_overlay::layer_overlay_rect(response.rect, 1);
                assert!(!app
                    .active_context()
                    .expect("live test scene")
                    .viewport_press_owned(&ctx, &response, layers.center()));
                assert!(app
                    .active_context()
                    .expect("live test scene")
                    .viewport_press_owned(&ctx, &response, response.rect.center()));
                assert!(!app
                    .active_context()
                    .expect("live test scene")
                    .viewport_press_owned(
                        &ctx,
                        &response,
                        response.rect.right_bottom() + egui::vec2(10.0, 10.0)
                    ));
            },
        )
        .drop_without_applying_deltas();
    }

    #[test]
    fn contact_controls_own_the_frame_that_closes_them_and_release_the_next() {
        let mut app = test_app("viewport-contact-owner");
        let mut scene = named_scene("subject", 0.0);
        let subject = scene.meshes()[0].id();
        let antagonist = push_named_layer(&mut scene, "antagonist", 2.0);
        app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
        app.workspace.scenes[0]
            .tools
            .contacts
            .open(crate::contact::state::ContactPair {
                subject,
                antagonist,
            });
        app.workspace.scenes[0].tools.contacts.toggle_details();
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
        let mut details_point = None;
        for closing_frame in [true, false] {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    let response = ui.allocate_response(ui.available_size(), egui::Sense::drag());
                    let _ = app
                        .active_context()
                        .expect("live test scene")
                        .show_contact_bar(ui, response.rect, &ctx);
                    if closing_frame {
                        let bar = super::super::contact::occupied_contact_bar_rect(
                            &ctx,
                            super::super::workspace::id::SceneKey::INITIAL,
                        )
                        .expect("bar drawn");
                        let details = super::super::contact::occupied_contact_details_rect(
                            &ctx,
                            super::super::workspace::id::SceneKey::INITIAL,
                        )
                        .expect("details drawn");
                        assert!(details.height() > 0.0);
                        details_point = Some(details.center());
                        app.workspace.scenes[0].tools.contacts.close();
                        assert!(!app
                            .active_context()
                            .expect("live test scene")
                            .viewport_press_owned(&ctx, &response, bar.center()));
                        assert!(!app
                            .active_context()
                            .expect("live test scene")
                            .viewport_press_owned(&ctx, &response, details.center()));
                    } else {
                        assert!(super::super::contact::occupied_contact_details_rect(
                            &ctx,
                            super::super::workspace::id::SceneKey::INITIAL
                        )
                        .is_none());
                        assert!(app
                            .active_context()
                            .expect("live test scene")
                            .viewport_press_owned(
                                &ctx,
                                &response,
                                details_point.expect("previous panel position")
                            ));
                    }
                },
            )
            .drop_without_applying_deltas();
        }
    }
}
