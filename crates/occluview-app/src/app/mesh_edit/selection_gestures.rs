//! Mesh selection gestures: marquee and lasso input during an edit session.

use eframe::egui;

use crate::app::SceneContext;
use crate::app::state_document::MeshSelectionDrag;
use crate::edit_mode::ScreenPolygonSelectionRequest;
use crate::i18n::message_id;
use crate::mesh_editor::overlay::EditorTab;
use crate::ui::theme::ThemeTokens;
use crate::viewer::lasso_capture::{self, LassoEvent};
use crate::viewer::pick_scene_hit;

/// Corner radius of the marquee selection outline in points.
const MARQUEE_RADIUS: f32 = 3.0;
/// Fill opacity of the marquee selection rectangle.
const MARQUEE_FILL_OPACITY: f32 = 0.08;
/// Stroke opacity of the marquee selection rectangle.
const MARQUEE_STROKE_OPACITY: f32 = 0.85;
/// Stroke width of the lasso outline in points.
const LASSO_STROKE_WIDTH: f32 = 1.5;
/// Opacity of the lasso close-handle hint line.
const LASSO_HINT_OPACITY: f32 = 0.48;

/// Whether the primary button was pressed or is down, and where the pointer counts.
/// A move in the same frame must not displace the point that was pressed.
fn primary_pointer_state(input: &egui::InputState) -> (bool, bool, Option<egui::Pos2>) {
    let press_pos = input.raw.events.iter().find_map(|event| match event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            ..
        } => Some(*pos),
        _ => None,
    });
    (
        input.pointer.button_pressed(egui::PointerButton::Primary),
        input.pointer.button_down(egui::PointerButton::Primary),
        press_pos.or_else(|| input.pointer.interact_pos()),
    )
}

impl SceneContext<'_> {
    /// Draw the active marquee rectangle or lasso outline in the viewport.
    pub(in crate::app) fn paint_mesh_selection_drag_overlay(&self, ui: &egui::Ui) {
        let Some(drag) = self.document.mesh_selection_drag.as_ref() else {
            return;
        };
        let accent = ThemeTokens::from_ui(ui).accent();
        match drag {
            MeshSelectionDrag::Rect { origin, current } => {
                let rect = egui::Rect::from_two_pos(*origin, *current);
                ui.painter().rect_filled(
                    rect,
                    MARQUEE_RADIUS,
                    accent.gamma_multiply(MARQUEE_FILL_OPACITY),
                );
                ui.painter().rect_stroke(
                    rect,
                    MARQUEE_RADIUS,
                    egui::Stroke::new(1.0_f32, accent.gamma_multiply(MARQUEE_STROKE_OPACITY)),
                    egui::StrokeKind::Middle,
                );
            }
            MeshSelectionDrag::Lasso { points } => {
                let Some(&first) = points.first() else {
                    return;
                };
                let stroke = egui::Stroke::new(LASSO_STROKE_WIDTH, accent);
                let (dash, gap) = (
                    crate::ui::theme::metrics::SPACE_S,
                    crate::ui::theme::metrics::SPACE_XS,
                );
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
                        let hint_color = accent.gamma_multiply(LASSO_HINT_OPACITY);
                        let hint = egui::Stroke::new(1.0_f32, hint_color);
                        ui.painter().extend(egui::Shape::dashed_line(
                            &[hover, first],
                            hint,
                            dash,
                            gap,
                        ));
                    }
                }
                // The circle marks the close handle.
                ui.painter().circle_stroke(
                    first,
                    crate::ui::theme::metrics::RADIUS_CELL_PX,
                    stroke,
                );
            }
        }
    }

    /// Start a primary-drag marquee during an edit session. Clear the stored drag when
    /// no primary drag or stop is present.
    fn begin_mesh_selection_drag(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
        pan_drag_active: bool,
    ) {
        let drag_allowed = self.document.edit_mode.has_active_session()
            && self.tools.editor_tab == EditorTab::EditMesh
            && !pan_drag_active
            && !ctx.input(|input| {
                input.pointer.button_down(egui::PointerButton::Secondary)
                    || input.pointer.button_down(egui::PointerButton::Middle)
            });
        if drag_allowed && response.drag_started_by(egui::PointerButton::Primary) {
            let origin = ctx.input(|input| input.pointer.press_origin());
            let current = response.interact_pointer_pos();
            if let (Some(origin), Some(current)) = (origin, current) {
                self.document.mesh_selection_drag =
                    Some(MeshSelectionDrag::Rect { origin, current });
                ctx.request_repaint();
            }
        } else if !response.dragged_by(egui::PointerButton::Primary) && !response.drag_stopped() {
            self.document.mesh_selection_drag = None;
        }
    }

    /// Track the marquee or armed lasso gesture in the viewport.
    pub(in crate::app) fn track_mesh_selection_drag(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
        viewport_rect: egui::Rect,
        pan_drag_active: bool,
    ) -> bool {
        // The armed lasso owns primary clicks on the Edit Mesh tab; otherwise the
        // marquee drag runs.
        if self.tools.editor_tab == EditorTab::EditMesh
            && self.document.edit_mode.lasso_armed()
            && self.document.edit_mode.has_active_session()
        {
            return self.track_polygon_lasso(ctx, response, viewport_rect, pan_drag_active);
        }

        // Object pick owns no drag; a click selects the component, a drag falls through.
        if self.document.edit_mode.object_mode() {
            return false;
        }

        self.begin_mesh_selection_drag(ctx, response, pan_drag_active);

        let Some(drag) = self.document.mesh_selection_drag.as_mut() else {
            return false;
        };
        let released = response.drag_stopped_by(egui::PointerButton::Primary);
        if (released || response.dragged_by(egui::PointerButton::Primary))
            && let Some(current) = response.interact_pointer_pos()
        {
            // The release frame carries the final corner of the marquee.
            if let MeshSelectionDrag::Rect {
                current: drag_current,
                ..
            } = drag
            {
                *drag_current = current;
            }
            ctx.request_repaint();
        }
        if !released {
            return false;
        }

        let finalized = self.document.mesh_selection_drag.take();
        let changed = match finalized {
            // Marquee is the lasso's region select as a 4-point polygon.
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

    /// One frame of input in, one `lasso_capture::decide` event out.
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

        // Consumed only while an outline is in progress. The modal check comes
        // first: the dialog also consumes Escape later in the same frame.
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
        let (pressed, down, pointer_pos) = ctx.input(primary_pointer_state);
        let double_clicked = response.double_clicked();

        let frame = lasso_capture::LassoFrameInput {
            pointer: lasso_capture::LassoPointerInput {
                pressed,
                down,
                // `contains_pointer` is false under an egui window, so a press on the
                // editor window never adds a lasso point.
                over_viewport: response.contains_pointer(),
            },
            keys: lasso_capture::LassoKeyInput { enter, escape },
            double_clicked,
            pointer_pos,
            first_point,
            last_point,
            point_count,
        };

        // Whether the lasso owns this frame's primary gesture, keeping it from
        // the face pick and the camera's double-click focus.
        let owns_primary = (pressed && frame.pointer.over_viewport) || double_clicked;

        match lasso_capture::decide(&frame) {
            LassoEvent::AddPoint(pos) => {
                self.lasso_add_point(ctx, pos);
                true
            }
            LassoEvent::Sample(pos) => {
                self.lasso_sample_point(ctx, pos);
                true
            }
            LassoEvent::Close => {
                self.lasso_close(ctx, viewport_rect);
                true
            }
            LassoEvent::Drop => {
                self.lasso_drop(ctx);
                true
            }
            LassoEvent::None => {
                // Too few points to close: say so and keep the outline.
                if outline_active
                    && (enter || double_clicked)
                    && point_count < lasso_capture::MIN_LASSO_POINTS
                {
                    self.scene_ui.status_message =
                        Some(self.ui.locale.tr(message_id!("lasso-needs-points")));
                }
                if outline_active {
                    ctx.request_repaint();
                }
                owns_primary
            }
        }
    }

    fn lasso_add_point(&mut self, ctx: &egui::Context, pos: egui::Pos2) {
        match &mut self.document.mesh_selection_drag {
            Some(MeshSelectionDrag::Lasso { points }) => points.push(pos),
            _ => {
                self.document.mesh_selection_drag =
                    Some(MeshSelectionDrag::Lasso { points: vec![pos] });
            }
        }
        ctx.request_repaint();
    }

    fn lasso_sample_point(&mut self, ctx: &egui::Context, pos: egui::Pos2) {
        if let Some(MeshSelectionDrag::Lasso { points }) = &mut self.document.mesh_selection_drag {
            points.push(pos);
            ctx.request_repaint();
        }
    }

    fn lasso_close(&mut self, ctx: &egui::Context, viewport_rect: egui::Rect) {
        if let Some(MeshSelectionDrag::Lasso { points }) = self.document.mesh_selection_drag.take()
        {
            self.commit_screen_polygon_selection(ctx, viewport_rect, &points);
        }
        ctx.request_repaint();
    }

    fn lasso_drop(&mut self, ctx: &egui::Context) {
        self.document.mesh_selection_drag = None;
        self.scene_ui.status_message = Some(self.ui.locale.tr(message_id!("lasso-dropped")));
        ctx.request_repaint();
    }

    /// Run one closed screen-space outline through the shared selection API; Shift un-marks.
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
            self.note_visible_selection_changed();
        }
        changed
    }

    /// Select the face or component under the primary click; Shift un-marks.
    /// Returns whether the click was applied to the selection.
    pub(in crate::app) fn handle_primary_face_selection_click(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
    ) -> bool {
        if !self.document.edit_mode.has_active_session()
            || self.tools.editor_tab != EditorTab::EditMesh
        {
            return false;
        }
        let camera = self.render.camera;
        let scene = self.document.scene.clone();
        let pointer = response.interact_pointer_pos();
        let unmark = ctx.input(|input| input.modifiers.shift);
        let Some(((camera, scene), pointer)) = camera.zip(scene).zip(pointer) else {
            return false;
        };
        let Some(hit) = pick_scene_hit(&camera, response.rect, pointer, &scene) else {
            return false;
        };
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
        self.note_visible_selection_changed();
        ctx.request_repaint();
        true
    }
}
