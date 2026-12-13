use super::super::{
    egui, live_viewport, paint_axis_gizmo, paint_scale_bar, AxisGizmoInput, Instant, SceneContext,
};

impl SceneContext<'_> {
    /// Draw one scene into its assigned canvas. The workspace root owns the
    /// shared `CentralPanel`, so scene rendering never changes global layout.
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
        let sense = if input_allowed {
            egui::Sense::click_and_drag()
        } else {
            egui::Sense::hover()
        };
        let live_viewport = self.render.live_viewport.clone();
        if let Some(live_viewport) = live_viewport {
            let response = root_ui.allocate_rect(viewport_rect, sense);
            // The callback paints into this rect in the egui render pass; its
            // camera and GPU state belong to this scene only.
            let live_px = response.rect.size() * ctx.pixels_per_point();
            let live_viewport_px = [
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                {
                    live_px.x.round().max(1.0) as u32
                },
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                {
                    live_px.y.round().max(1.0) as u32
                },
            ];
            if self.render.live_viewport_px != Some(live_viewport_px) {
                self.render.live_viewport_px = Some(live_viewport_px);
                self.render.invalidation.request_redraw();
            }
            root_ui
                .painter()
                .add(live_viewport::paint_callback(response.rect, live_viewport));
            self.show_viewport_overlays(root_ui, &response, ctx, input_allowed);
        } else if let Some(texture) = self
            .render
            .rendered
            .as_ref()
            .map(|rendered| rendered.texture.clone())
        {
            let available = viewport_rect.size();
            let response = root_ui.put(
                viewport_rect,
                egui::Image::new((texture.id(), available)).sense(sense),
            );
            self.show_viewport_overlays(root_ui, &response, ctx, input_allowed);
        } else if self
            .document
            .scene
            .as_ref()
            .is_none_or(|scene| scene.meshes().is_empty())
        {
            let response = root_ui.allocate_rect(viewport_rect, sense);
            self.show_viewport_overlays(root_ui, &response, ctx, input_allowed);
        } else {
            root_ui.scope_builder(egui::UiBuilder::new().max_rect(viewport_rect), |ui| {
                ui.centered_and_justified(egui::Ui::spinner);
            });
        }
    }

    /// Draws this pane's overlays and arbitrates their input. The shared
    /// Layers panel belongs to the workspace root, after every scene surface.
    fn show_viewport_overlays(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        ctx: &egui::Context,
        input_allowed: bool,
    ) {
        // Advertise the viewport as a drop target while files hover, without
        // painting a border over the model.
        Self::set_drop_hover_cursor_if_hovering(ctx);
        if self
            .document
            .scene
            .as_ref()
            .is_none_or(|scene| scene.meshes().is_empty())
        {
            // No scene: a centered call to action. The camera- and scene-
            // dependent overlays below stay absent, so the viewport menu still
            // opens here.
            self.show_empty_state(ui, response, ctx);
        }
        let mut axis_snap = None;
        if let Some(camera) = self.render.camera.as_ref() {
            paint_scale_bar(
                ui,
                response.rect,
                camera,
                self.persistence.settings.unit_display,
                self.persistence.settings.viewport_background,
                &self.ui.locale,
            );
            if self.document.scene.as_ref().is_some_and(|scene| {
                scene.meshes().iter().any(|layer| layer.visible
                    && layer.import_units().confidence == occluview_core::UnitConfidence::Ambiguous)
            }) {
                ui.painter().text(
                    response.rect.left_bottom() + egui::vec2(16.0, -52.0),
                    egui::Align2::LEFT_BOTTOM,
                    self.ui.locale.tr(crate::i18n::message_id!("measure-units-unverified")),
                    egui::FontId::proportional(11.0),
                    crate::ui::ui_theme::viewport_ink(
                        self.persistence.settings.viewport_background.is_dark(),
                    ),
                );
            }
        }
        if let Some(camera) = self.render.camera.as_ref() {
            let gizmo_hidden = self.axis_gizmo_is_hidden();
            if !gizmo_hidden {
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
        self.paint_mesh_selection_drag_overlay_impl(ui);
        // Resolve the contact strip and its dynamically sized details panel
        // before scene tools inspect raw press positions on this same layer.
        self.drain_contacts_worker(ctx);
        self.sync_contacts_with_scene(ctx);
        let contact_ui_consumed = self.show_contact_bar(ui, response.rect, ctx);
        self.show_contact_hover(ui, response, ctx);
        let bridge_ui_consumed = self.show_bridge_split_overlay(ui, response, ctx);
        let cut_ui_consumed = self.show_cut_tool_overlay(ui, response.rect, ctx);
        // A click the axis gizmo snapped on never doubles as a measure anchor.
        let align_ui_consumed =
            self.show_align_tool_overlay(ui, response, axis_snap.is_some(), ctx);
        let contact_ui_consumed = contact_ui_consumed && !align_ui_consumed;
        let measure_ui_consumed =
            self.show_measure_tool_overlay(ui, response, axis_snap.is_some(), ctx);
        self.handle_contact_escape(ctx);
        if let Some(axis) = axis_snap {
            if let Some(camera) = self.render.camera.as_mut().filter(|_| input_allowed) {
                camera.snap_to_axis(axis);
                self.request_camera_repaint(ctx);
            }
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
        // Input resolves and caches the authoritative sculpt hit first. The
        // visual cursor then reuses it for held drags and publishes its GPU
        // uniforms before the callback's render pass executes.
        self.paint_sculpt_cursor_impl(ui, response);
    }

    fn log_skipped_tool_input_for_pane(&mut self, ctx: &egui::Context, viewport: egui::Rect) {
        let pressed = ctx.input(|input| {
            input.raw.events.iter().any(|event| {
                matches!(event, egui::Event::PointerButton { pos, pressed: true, .. }
                if viewport.contains(*pos))
            })
        });
        self.scene_ui.log_skipped_tool_input(
            super::super::state_ui::ToolGateState {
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

    /// Keep scene annotations visible while controls belong to another pane.
    /// Painting the saved result must never advance the inactive tool's input.
    fn paint_passive_tool_overlays(
        &mut self,
        ui: &mut egui::Ui,
        viewport: egui::Rect,
        ctx: &egui::Context,
    ) {
        self.paint_mesh_selection_drag_overlay_impl(ui);
        if let Some(camera) = self.render.camera {
            crate::measure::measure_overlay::paint_measurements(
                ui.painter(),
                &camera,
                viewport,
                &self.tools.measure,
                self.persistence.settings.unit_display,
                None,
                self.persistence.settings.ruler_line_angle,
                &self.ui.locale,
            );
            if self.tools.align.tool.is_armed() {
                if let Some(scene) = self.document.scene.as_deref() {
                    crate::align::align_overlay::paint_pairs(
                        ui.painter(),
                        &crate::align::align_overlay::PairPaint {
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
        }
        ui.scope(|ui| {
            ui.disable();
            self.show_cut_tool_overlay(ui, viewport, ctx);
            self.show_contact_bar(ui, viewport, ctx);
        });
    }

    pub(in crate::app) fn render_pending_frame(&mut self, ctx: &egui::Context) {
        if self.render.invalidation.redraw_pending() {
            if self.render.live_viewport.is_some() {
                self.sync_live_viewport();
            } else if !self.offscreen_available() {
                self.render.invalidation.consume_redraw();
                // The deferred retry has no other wake-up; without the
                // scheduled repaint a still window never retries.
                if let Some(deadline) = self.render.offscreen_retry_after {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    ctx.request_repaint_after(remaining);
                }
            } else {
                self.render_now(ctx);
            }
            if self.render.live_viewport.is_some() || self.offscreen_available() {
                ctx.request_repaint();
            }
        }
    }
}

#[cfg(test)]
mod scene_input_tests;
