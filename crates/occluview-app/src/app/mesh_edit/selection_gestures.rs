use super::super::mesh_editor_overlay as mesh_editor;
use super::super::{
    egui, pick_scene_hit, MeshSelectionDrag, SceneContext, ScreenPolygonSelectionRequest,
};
use crate::viewer::lasso_capture::{self, LassoEvent};

impl SceneContext<'_> {
    pub(in crate::app) fn paint_mesh_selection_drag_overlay_impl(&self, ui: &egui::Ui) {
        let Some(drag) = self.document.mesh_selection_drag.as_ref() else {
            return;
        };
        match drag {
            MeshSelectionDrag::Rect { .. } => {
                let rect = drag.rect();
                ui.painter().rect_filled(
                    rect,
                    3.0,
                    crate::ui::ui_theme::ThemeTokens::from_ui(ui).accent().gamma_multiply(0.08),
                );
                ui.painter().rect_stroke(
                    rect,
                    3.0,
                    egui::Stroke::new(1.0_f32, crate::ui::ui_theme::ThemeTokens::from_ui(ui).accent().gamma_multiply(0.85)),
                    egui::StrokeKind::Middle,
                );
            }
            MeshSelectionDrag::Lasso { points } => {
                // Dashed ribbon with no fill; the cursor adds a rubber band and
                // a fainter hint back to the first point.
                let Some(&first) = points.first() else {
                    return;
                };
                let stroke = egui::Stroke::new(1.5_f32, crate::ui::ui_theme::ThemeTokens::from_ui(ui).accent());
                let (dash, gap) = (6.0, 4.0);
                if points.len() >= 2 {
                    ui.painter()
                        .extend(egui::Shape::dashed_line(points, stroke, dash, gap));
                }
                if let Some(hover) = ui.ctx().pointer_hover_pos() {
                    if let Some(&last) = points.last() {
                        ui.painter().extend(egui::Shape::dashed_line(
                            &[last, hover],
                            stroke,
                            dash,
                            gap,
                        ));
                    }
                    if points.len() >= 2 {
                        let hint_color = crate::ui::ui_theme::ThemeTokens::from_ui(ui).accent().gamma_multiply(0.48);
                        let hint = egui::Stroke::new(1.0_f32, hint_color);
                        ui.painter().extend(egui::Shape::dashed_line(
                            &[hover, first],
                            hint,
                            dash,
                            gap,
                        ));
                    }
                }
                // Close target: once the outline has lasso_capture::MIN_LASSO_POINTS
                // points, a press within CLOSE_FIRST_RADIUS_PX of the first closes
                // it; the circle marks the handle.
                ui.painter().circle_stroke(first, 4.0, stroke);
            }
        }
    }

    pub(in crate::app) fn track_mesh_selection_drag(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
        viewport_rect: egui::Rect,
        pan_drag_active: bool,
    ) -> bool {
        // The armed lasso owns primary clicks; the default mode is the marquee
        // rectangle drag below.
        if self.document.edit_mode.lasso_armed() && self.document.edit_mode.has_active_session() {
            return self.track_polygon_lasso(ctx, response, viewport_rect, pan_drag_active);
        }

        // Object pick owns no drag: a stationary primary click (handled in
        // `handle_primary_face_selection_click`) selects the whole component;
        // a drag falls through so the camera keeps orbit/pan/zoom.
        if self.document.edit_mode.object_mode() {
            return false;
        }

        self.begin_mesh_selection_drag(ctx, response, pan_drag_active);

        let Some(drag) = self.document.mesh_selection_drag.as_mut() else {
            return false;
        };
        if response.dragged_by(egui::PointerButton::Primary) {
            if let Some(current) = response.interact_pointer_pos() {
                if let MeshSelectionDrag::Rect {
                    current: drag_current,
                    ..
                } = drag
                {
                    *drag_current = current;
                }
                ctx.request_repaint();
            }
            return false;
        }
        if !response.drag_stopped_by(egui::PointerButton::Primary) {
            return false;
        }

        let finalized = self.document.mesh_selection_drag.take();
        let changed = match finalized {
            // The marquee is the same region select as the lasso, expressed as
            // a 4-point polygon: one inclusion rule, Surface/Through honored.
            Some(MeshSelectionDrag::Rect { origin, current }) => {
                let rect = egui::Rect::from_two_pos(origin, current);
                let corners = [
                    rect.left_top(),
                    rect.right_top(),
                    rect.right_bottom(),
                    rect.left_bottom(),
                ];
                self.commit_screen_polygon_selection(ctx, viewport_rect, &corners)
            }
            _ => false,
        };
        ctx.request_repaint();
        changed
    }

    /// One frame of egui input in, one `lasso_capture::decide` event out; the
    /// decisions belong in that state machine, not here.
    ///
    /// Press-edge capture, not click-release (egui drops a moved click as a
    /// drag). A press adds a corner, a held drag samples freehand, and Enter, a
    /// double-click or the first-point handle closes; Esc drops and stays armed.
    fn track_polygon_lasso(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
        viewport_rect: egui::Rect,
        pan_drag_active: bool,
    ) -> bool {
        // LMB+RMB pan takes the primary drag away from the lasso.
        if pan_drag_active {
            return false;
        }

        let (outline_active, point_count, first_point, last_point) =
            match &self.document.mesh_selection_drag {
                Some(MeshSelectionDrag::Lasso { points }) => (
                    true,
                    points.len(),
                    points.first().copied(),
                    points.last().copied(),
                ),
                _ => (false, 0, None, None),
            };

        // Enter/Esc are consumed only while an outline is in progress, so they
        // keep their normal meaning elsewhere. The modal check comes first: the
        // dialog consumes Escape later in the same frame, so eating it here would
        // leave the modal open while dropping the outline.
        let (enter, escape) = if outline_active && !self.ui.modal_dialog_open() {
            ctx.input_mut(|input| {
                (
                    input.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                    input.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
                )
            })
        } else {
            (false, false)
        };
        let (pressed, down, pointer_pos) = ctx.input(|input| {
            (
                input.pointer.button_pressed(egui::PointerButton::Primary),
                input.pointer.button_down(egui::PointerButton::Primary),
                input.pointer.interact_pos(),
            )
        });
        let double_clicked = response.double_clicked();

        let frame = lasso_capture::LassoFrameInput {
            pressed,
            down,
            double_clicked,
            enter,
            escape,
            // `contains_pointer` stays true through a drag but is false when an
            // egui window covers the cursor, so a press on the mesh-editor window
            // never adds a lasso point.
            over_viewport: response.contains_pointer(),
            pointer_pos,
            first_point,
            last_point,
            point_count,
        };

        // True when the lasso owns this frame's primary gesture, so a primary
        // press or double-click does not reach the face pick or the camera's
        // double-click focus. RMB orbit, MMB retarget and wheel zoom set none of
        // these, so they still fall through.
        let owns_primary = (pressed && frame.over_viewport) || double_clicked;

        match lasso_capture::decide(&frame) {
            LassoEvent::AddPoint(pos) => {
                match &mut self.document.mesh_selection_drag {
                    Some(MeshSelectionDrag::Lasso { points }) => points.push(pos),
                    _ => {
                        self.document.mesh_selection_drag =
                            Some(MeshSelectionDrag::Lasso { points: vec![pos] });
                    }
                }
                ctx.request_repaint();
                true
            }
            LassoEvent::Sample(pos) => {
                if let Some(MeshSelectionDrag::Lasso { points }) =
                    &mut self.document.mesh_selection_drag
                {
                    points.push(pos);
                    ctx.request_repaint();
                }
                true
            }
            LassoEvent::Close => {
                if let Some(MeshSelectionDrag::Lasso { points }) =
                    self.document.mesh_selection_drag.take()
                {
                    self.commit_screen_polygon_selection(ctx, viewport_rect, &points);
                }
                ctx.request_repaint();
                true
            }
            LassoEvent::Drop => {
                self.document.mesh_selection_drag = None;
                self.scene_ui.status_message =
                    Some(self.ui.locale.tr(crate::i18n::message_id!("lasso-dropped")));
                ctx.request_repaint();
                true
            }
            LassoEvent::None => {
                // A close gesture with too few points: tell the operator and keep
                // the outline so they can add more.
                if outline_active
                    && (enter || double_clicked)
                    && point_count < lasso_capture::MIN_LASSO_POINTS
                {
                    self.scene_ui.status_message = Some(
                        self.ui
                            .locale
                            .tr(crate::i18n::message_id!("lasso-needs-points")),
                    );
                }
                if outline_active {
                    // Keep the rubber-band segment tracking the live cursor.
                    ctx.request_repaint();
                }
                owns_primary
            }
        }
    }

    /// Run one closed screen-space outline through the shared selection API.
    /// Dental CAD convention: outlines accumulate; holding Shift un-marks.
    fn commit_screen_polygon_selection(
        &mut self,
        ctx: &egui::Context,
        viewport_rect: egui::Rect,
        polygon_px: &[egui::Pos2],
    ) -> bool {
        let unmark = ctx.input(|input| input.modifiers.shift);
        let camera = self.render.camera;
        let scene = self.document.scene.clone();
        let Some((camera, scene)) = camera.zip(scene) else {
            return false;
        };
        let changed = self.document.edit_mode.select_faces_in_screen_polygon(
            &scene,
            &camera,
            ScreenPolygonSelectionRequest {
                viewport_rect,
                polygon_px,
                unmark,
                through_mesh: self.document.edit_mode.through_mesh(),
            },
        );
        if changed {
            self.render.invalidation.selection_changed();
            self.update_visible_selection_status();
        }
        changed
    }

    pub(in crate::app) fn handle_primary_face_selection_click(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
    ) -> bool {
        if !self.document.edit_mode.has_active_session()
            || self.tools.editor_tab != mesh_editor::EditorTab::EditMesh
        {
            return false;
        }
        let camera = self.render.camera;
        let scene = self.document.scene.clone();
        let pointer = response.interact_pointer_pos();
        // A click marks the face; Shift-click un-marks it.
        let unmark = ctx.input(|input| input.modifiers.shift);
        let Some(((camera, scene), pointer)) = camera.zip(scene).zip(pointer) else {
            return false;
        };
        let Some(hit) = pick_scene_hit(&camera, response.rect, pointer, &scene) else {
            return false;
        };
        // Object pick selects the whole component under the cursor; the default
        // single-face click marks just the picked facet. Shift un-marks in both.
        let acted = if self.document.edit_mode.object_mode() {
            self.document
                .edit_mode
                .select_component_hit(&scene, hit, unmark)
        } else {
            self.document
                .edit_mode
                .select_face_hit_with_mode(&scene, hit, unmark)
        };
        if !acted {
            return false;
        }
        self.render.invalidation.selection_changed();
        self.update_visible_selection_status();
        ctx.request_repaint();
        true
    }
}
