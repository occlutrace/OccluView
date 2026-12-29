//! Scene rendering: viewport paint passes, overlays, gizmo input, and frame timing.

use std::time::Instant;

use eframe::egui;

use occluview_core::{CameraAxisView, UnitConfidence};

use crate::align::overlay::{PairPaint, paint_pairs};
use crate::app::SceneContext;
use crate::app::scale_bar::{ScaleBarPaint, paint_scale_bar};
use crate::app::state_ui::ToolGateState;
use crate::app::viewport_overlays::set_drop_hover_cursor;
use crate::i18n::message_id;
use crate::live_viewport;
use crate::measure::overlay::{MeasurementOverlay, paint_measurements};
use crate::ui::theme::viewport_ink;
use crate::viewer::{AxisGizmoInput, paint_axis_gizmo};

/// Vertical offset of the unverified-units warning in points.
const UNVERIFIED_UNITS_OFFSET_Y: f32 = -52.0;
/// Font size of the unverified-units warning in points.
const UNVERIFIED_UNITS_FONT_SIZE: f32 = 11.0;

/// What the 3D view listens for. It takes the pointer and stays out of the Tab order: it shows no
/// focus, and its keys work wherever the focus is.
fn viewport_sense(input_allowed: bool) -> egui::Sense {
    if input_allowed {
        egui::Sense::CLICK | egui::Sense::DRAG
    } else {
        egui::Sense::hover()
    }
}

impl SceneContext<'_> {
    /// Draw one scene into its assigned canvas; the workspace root owns the `CentralPanel`.
    pub(in crate::app) fn show_pane(
        &mut self,
        root_ui: &mut egui::Ui,
        viewport_rect: egui::Rect,
        workspace_rect: egui::Rect,
        ctx: &egui::Context,
    ) {
        self.workspace_rect = Some(workspace_rect);
        self.sync_render_extent(viewport_rect.size(), ctx.pixels_per_point());
        let input_allowed = self.is_active && self.input_allowed;
        if input_allowed {
            self.handle_edit_shortcuts(ctx);
        }
        let sense = viewport_sense(input_allowed);
        let live_viewport = self.render.live_viewport.clone();
        let response = if let Some(live_viewport) = live_viewport {
            let response = root_ui.allocate_rect(viewport_rect, sense);
            // The callback paints this rect in the render pass; its GPU state is scene-local.
            let live_px = response.rect.size() * ctx.pixels_per_point();
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "the rounded viewport pixel extent is clamped to at least one"
            )]
            let live_viewport_px = [
                live_px.x.round().max(1.0) as u32,
                live_px.y.round().max(1.0) as u32,
            ];
            if self.render.live_viewport_px != Some(live_viewport_px) {
                self.render.live_viewport_px = Some(live_viewport_px);
                self.render.invalidation.request_redraw();
            }
            root_ui
                .painter()
                .add(live_viewport::paint_callback(response.rect, live_viewport));
            Some(response)
        } else if let Some(texture) = self
            .render
            .rendered
            .as_ref()
            .map(|rendered| rendered.texture.clone())
        {
            let available = viewport_rect.size();
            Some(root_ui.put(
                viewport_rect,
                egui::Image::new((texture.id(), available)).sense(sense),
            ))
        } else if self
            .document
            .scene
            .as_ref()
            .is_none_or(|scene| scene.meshes().is_empty())
        {
            Some(root_ui.allocate_rect(viewport_rect, sense))
        } else {
            root_ui.scope_builder(egui::UiBuilder::new().max_rect(viewport_rect), |ui| {
                ui.centered_and_justified(egui::Ui::spinner);
            });
            None
        };
        if let Some(response) = response {
            self.show_viewport_overlays(root_ui, &response, ctx, input_allowed);
        }
    }

    /// Draw this pane's overlays and arbitrate their input; the Layers panel is the root's.
    fn paint_pane_overlays(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        ctx: &egui::Context,
    ) -> Option<CameraAxisView> {
        set_drop_hover_cursor(ctx);
        if self
            .document
            .scene
            .as_ref()
            .is_none_or(|scene| scene.meshes().is_empty())
        {
            self.show_empty_state(ui, response, ctx);
        }
        let mut axis_snap = None;
        if let Some(camera) = self.render.camera.as_ref() {
            paint_scale_bar(
                ui,
                ScaleBarPaint {
                    image_rect: response.rect,
                    camera,
                    unit: self.persistence.settings.unit_display,
                    background: self.persistence.settings.viewport_background,
                    locale: &self.ui.locale,
                },
            );
            if self.document.scene.as_ref().is_some_and(|scene| {
                scene.meshes().iter().any(|layer| {
                    layer.visible && layer.import_units().confidence == UnitConfidence::Ambiguous
                })
            }) {
                ui.painter().text(
                    response.rect.left_bottom()
                        + egui::vec2(
                            crate::ui::theme::metrics::SPACE_XL,
                            UNVERIFIED_UNITS_OFFSET_Y,
                        ),
                    egui::Align2::LEFT_BOTTOM,
                    self.ui.locale.tr(message_id!("measure-units-unverified")),
                    egui::FontId::proportional(UNVERIFIED_UNITS_FONT_SIZE),
                    viewport_ink(self.persistence.settings.viewport_background.is_dark()),
                );
            }
            if !self.axis_gizmo_is_hidden() {
                let gizmo_avoid = self.active_section_panel_rect(response.rect);
                axis_snap = paint_axis_gizmo(AxisGizmoInput {
                    ui,
                    image_rect: response.rect,
                    camera,
                    response,
                    avoid: gizmo_avoid,
                    background: self.persistence.settings.viewport_background,
                });
            }
        }
        axis_snap
    }

    fn show_viewport_overlays(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        ctx: &egui::Context,
        input_allowed: bool,
    ) {
        let axis_snap = self.paint_pane_overlays(ui, response, ctx);
        if self.is_active {
            self.show_status_overlay(ui, response.rect);
        }
        let tool_ui_allowed =
            self.is_active && ctx.input(|input| input.focused) && !self.ui.modal_dialog_open();
        self.log_skipped_tool_input_for_pane(ctx, response.rect);
        if !tool_ui_allowed {
            self.publish_sculpt_cursor(None);
            self.paint_passive_tool_overlays(ui, response.rect, ctx);
            return;
        }
        self.show_mesh_editor_overlay(response.rect, ctx);
        self.paint_mesh_selection_drag_overlay(ui);
        // Contact strip first, so scene tools see its consumed presses.
        self.drain_contacts_worker(ctx);
        self.sync_contacts_with_scene(ctx);
        let contact_ui_consumed = self.show_contact_bar(ui, response.rect, ctx);
        self.show_contact_hover(ui, response, ctx);
        self.show_contact_probe(ui, response.rect);
        let bridge_ui_consumed = self.show_bridge_split_overlay(ui, response, ctx);
        let cut_ui_consumed = self.show_cut_tool_overlay(ui, response.rect, ctx);
        // A click the axis gizmo snapped on never doubles as a measure anchor, align pick
        // or face selection.
        let align_ui_consumed =
            self.show_align_tool_overlay(ui, response, axis_snap.is_some(), ctx);
        let measure_ui_consumed =
            self.show_measure_tool_overlay(ui, response, axis_snap.is_some(), ctx);
        self.handle_contact_escape(ctx);
        self.handle_contact_probe_key(ctx, response.rect);
        if let Some(axis) = axis_snap
            && let Some(camera) = self.render.camera.as_mut().filter(|_| input_allowed)
        {
            camera.snap_to_axis(axis);
            self.request_camera_repaint(ctx);
        }
        if input_allowed
            && !bridge_ui_consumed
            && !cut_ui_consumed
            && !measure_ui_consumed
            && !align_ui_consumed
            && !contact_ui_consumed
        {
            self.handle_viewport_input(ctx, response, response.rect, axis_snap.is_some());
        }
        // The sculpt hit resolves once and is reused by the cursor and its GPU uniforms.
        self.paint_sculpt_cursor(ui, response);
    }

    fn log_skipped_tool_input_for_pane(&mut self, ctx: &egui::Context, viewport: egui::Rect) {
        let pressed = ctx.input(|input| {
            input.raw.events.iter().any(|event| {
                matches!(event, egui::Event::PointerButton { pos, pressed: true, .. }
                if viewport.contains(*pos))
            })
        });
        self.scene_ui.log_skipped_tool_input(
            ToolGateState {
                scene_key: self.scene_key,
                active_scene_key: self.active_scene_key,
                is_active: self.is_active,
                window_focused: ctx.input(|input| input.focused),
                modal_dialog_open: self.ui.modal_dialog_open(),
                input_route: self.input_route,
                capture_owner: self.input_capture,
            },
            pressed,
        );
    }

    /// Paint measurements, align pairs and disabled tool bars so annotations stay
    /// visible when tool input belongs to another pane, the window is unfocused or
    /// a dialog is open, without advancing that input.
    fn paint_passive_tool_overlays(
        &mut self,
        ui: &mut egui::Ui,
        viewport: egui::Rect,
        ctx: &egui::Context,
    ) {
        self.paint_mesh_selection_drag_overlay(ui);
        if let Some(camera) = self.render.camera {
            paint_measurements(MeasurementOverlay {
                painter: ui.painter(),
                camera: &camera,
                viewport_rect: viewport,
                tool: &self.tools.measure,
                unit: self.persistence.settings.unit_display,
                hover: None,
                line_angle: self.persistence.settings.ruler_line_angle,
                locale: &self.ui.locale,
            });
            if self.tools.align.tool.is_armed()
                && let Some(scene) = self.document.scene.as_deref()
            {
                paint_pairs(
                    ui.painter(),
                    &PairPaint {
                        camera: &camera,
                        viewport_rect: viewport,
                        scene,
                        tool: &self.tools.align.tool,
                        rejected: &self.tools.align.rejected,
                        hover: None,
                    },
                );
            }
        }
        ui.scope(|ui| {
            ui.disable();
            self.show_cut_tool_overlay(ui, viewport, ctx);
            self.show_contact_bar(ui, viewport, ctx);
        });
    }

    /// Render the frame a pending redraw asks for: a live viewport updates the
    /// shared GPU state, an offscreen pane renders when a device is available,
    /// and an unavailable one defers to its retry deadline. Requests another
    /// repaint while either path can draw.
    pub(in crate::app) fn render_pending_frame(&mut self, ctx: &egui::Context) {
        if self.render.invalidation.redraw_pending() {
            if self.render.live_viewport.is_some() {
                self.sync_live_viewport();
            } else if !self.offscreen_available() {
                self.defer_offscreen_retry(ctx);
            } else {
                self.render_now(ctx);
                self.defer_offscreen_retry(ctx);
            }
            if self.render.live_viewport.is_some() || self.offscreen_available() {
                ctx.request_repaint();
            }
        }
    }

    /// Keep a frame pending across an offscreen retry delay and wake the UI at
    /// its deadline; a latched path drops the frame instead.
    fn defer_offscreen_retry(&mut self, ctx: &egui::Context) {
        if self.render.offscreen_failed {
            self.render.invalidation.consume_redraw();
            return;
        }
        let Some(deadline) = self.render.offscreen_retry_after else {
            return;
        };
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            self.render.offscreen_retry_after = None;
            return;
        }
        self.render.invalidation.request_redraw();
        ctx.request_repaint_after(remaining);
    }
}

#[cfg(test)]
mod test_support;

#[cfg(test)]
mod tests;
