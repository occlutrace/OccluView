use eframe::egui;
use glam::{Vec2, Vec3};
use occluview_core::Camera;

use crate::app::state_document::MeshSelectionDrag;
use crate::app::SceneContext;
use crate::app_settings::{ScrollBehavior, Settings};
use crate::mesh_editor::overlay;
use crate::viewer::{
    desired_render_extent_px, orbit_delta_from_drag, pick_scene_point,
    render_extent_change_requires_rerender, viewport_orbit_drag_active,
    viewport_pan_drag_active, zoom_factor_from_scroll,
};

use super::wheel_input::{raw_wheel_delta, take_raw_point_wheel_delta_for_pan};

#[derive(Clone, Copy)]
struct SecondaryPointerSample {
    pressed: bool,
    released: bool,
    down: bool,
    motion: egui::Vec2,
}

fn secondary_pointer_sample(ctx: &egui::Context) -> SecondaryPointerSample {
    ctx.input(|input| SecondaryPointerSample {
        pressed: input.pointer.button_pressed(egui::PointerButton::Secondary),
        released: input
            .pointer
            .button_released(egui::PointerButton::Secondary),
        down: input.pointer.button_down(egui::PointerButton::Secondary),
        motion: input.pointer.motion().unwrap_or(input.pointer.delta()),
    })
}

fn pan_camera_from_point_scroll(
    camera: &mut Camera,
    ctx: &egui::Context,
    viewport_rect: egui::Rect,
    behavior: ScrollBehavior,
) -> bool {
    let scroll = take_raw_point_wheel_delta_for_pan(ctx, behavior);
    if scroll == egui::Vec2::ZERO || !scroll.is_finite() {
        return false;
    }
    let viewport_size = viewport_rect.size();
    camera.pan_screen(
        Vec2::new(-scroll.x, -scroll.y),
        Vec2::new(viewport_size.x.max(1.0), viewport_size.y.max(1.0)),
    );
    true
}

fn pan_camera_from_drag(camera: &mut Camera, delta: egui::Vec2, viewport_size: egui::Vec2) {
    camera.pan_screen(
        Vec2::new(delta.x, delta.y),
        Vec2::new(viewport_size.x.max(1.0), viewport_size.y.max(1.0)),
    );
}

fn orbit_camera_from_drag(
    camera: &mut Camera,
    motion: egui::Vec2,
    viewport_size: egui::Vec2,
    sensitivity: f32,
) -> bool {
    let Some(mut orbit_delta) = orbit_delta_from_drag(motion, viewport_size) else {
        return false;
    };
    orbit_delta.x *= sensitivity;
    orbit_delta.y *= sensitivity;
    camera.orbit_view_by(orbit_delta.x, orbit_delta.y);
    true
}

/// Apply wheel and pinch input: macOS pixel scroll pans when `scroll_behavior` is `Pan`, all other input zooms. Returns whether the camera changed.
pub(super) fn update_camera_from_scroll(
    camera: &mut Camera,
    ctx: &egui::Context,
    viewport_rect: egui::Rect,
    settings: &Settings,
) -> bool {
    let scroll_behavior = if cfg!(target_os = "macos") {
        settings.scroll_behavior
    } else {
        ScrollBehavior::Zoom
    };
    let mut changed = pan_camera_from_point_scroll(camera, ctx, viewport_rect, scroll_behavior);
    if let Some(pointer) = ctx.input(|input| input.pointer.hover_pos()) {
        changed |= zoom_camera_from_wheel(
            camera,
            ctx,
            settings.zoom_sensitivity(),
            viewport_rect,
            pointer,
        );
    }
    changed
}

/// Zoom at `pointer` by wheel and pinch factors raised to `zoom_sensitivity`; invalid pinch factors are ignored. Returns whether the camera changed.
pub(super) fn zoom_camera_from_wheel(
    camera: &mut Camera,
    ctx: &egui::Context,
    zoom_sensitivity: f32,
    viewport_rect: egui::Rect,
    pointer: egui::Pos2,
) -> bool {
    let wheel_zoom = zoom_factor_from_scroll(raw_wheel_delta(ctx).y);
    // egui-winit reports macOS pinch as `Event::Zoom`, opposite to the camera's
    // height scale.
    let pinch_zoom = ctx.input(|input| {
        input.raw.events.iter().fold(1.0, |factor, event| {
            let egui::Event::Zoom(gesture_factor) = event else {
                return factor;
            };
            if gesture_factor.is_finite() && *gesture_factor > 0.0 {
                let candidate = factor / *gesture_factor;
                if candidate.is_finite() && candidate > 0.0 {
                    candidate
                } else {
                    factor
                }
            } else {
                factor
            }
        })
    });
    let zoom = wheel_zoom * pinch_zoom;
    if (zoom - 1.0).abs() > f32::EPSILON {
        // Sensitivity is an exponent on the zoom factor.
        return camera.zoom_at_screen_point(
            zoom.powf(zoom_sensitivity),
            Vec2::new(
                pointer.x - viewport_rect.left(),
                pointer.y - viewport_rect.top(),
            ),
            Vec2::new(viewport_rect.width(), viewport_rect.height()),
        );
    }
    false
}

/// Cursor grab command and visibility for one lock state: locked grabs and hides, unlocked releases and shows.
#[must_use]
fn orbit_cursor_commands(locked: bool) -> (egui::CursorGrab, bool) {
    let grab = if locked {
        egui::CursorGrab::Locked
    } else {
        egui::CursorGrab::None
    };
    (grab, !locked)
}

impl SceneContext<'_> {
    /// Latch the orbit cursor grab unless this viewport already holds it.
    pub(super) fn grab_viewport_orbit_cursor(&mut self, ctx: &egui::Context) {
        if self.ui.viewport_orbit_cursor_grabbed {
            return;
        }
        self.set_viewport_orbit_cursor(ctx, true);
    }

    /// Release the orbit cursor grab when this viewport currently holds it.
    pub(super) fn release_viewport_orbit_cursor(&mut self, ctx: &egui::Context) {
        if !self.ui.viewport_orbit_cursor_grabbed {
            return;
        }
        self.set_viewport_orbit_cursor(ctx, false);
    }

    /// Apply one lock state: grab, visibility, and the remembered state bit.
    fn set_viewport_orbit_cursor(&mut self, ctx: &egui::Context, locked: bool) {
        let (grab, visible) = orbit_cursor_commands(locked);
        ctx.send_viewport_cmd(egui::ViewportCommand::CursorGrab(grab));
        ctx.send_viewport_cmd(egui::ViewportCommand::CursorVisible(visible));
        self.ui.viewport_orbit_cursor_grabbed = locked;
    }

    /// Release the orbit cursor grab unless the focused window still has the secondary button down.
    pub(super) fn release_viewport_orbit_cursor_if_inactive(&mut self, ctx: &egui::Context) {
        let secondary_drag_possible =
            ctx.input(|i| i.focused && i.pointer.button_down(egui::PointerButton::Secondary));
        if !secondary_drag_possible {
            self.release_viewport_orbit_cursor(ctx);
        }
    }

    /// Consume a cut-view render request and render the offscreen slice when active, in Mesh mode and renderable.
    pub(super) fn maybe_render_cut_view(&mut self, ctx: &egui::Context) {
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

    /// Track an open scene's viewport aspect and, past the rerender threshold, the render extent; invalid sizes are ignored.
    pub(super) fn sync_render_extent(
        &mut self,
        viewport_points: egui::Vec2,
        pixels_per_point: f32,
    ) {
        if self.document.scene.is_none() {
            return;
        }
        let Some(desired) = desired_render_extent_px(viewport_points, pixels_per_point) else {
            return;
        };
        let aspect = viewport_points.x / viewport_points.y;
        if !aspect.is_finite() || aspect <= 0.0 {
            return;
        }
        if self.render.viewport_aspect.to_bits() != aspect.to_bits() {
            self.render.viewport_aspect = aspect;
            self.render.invalidation.request_redraw();
        }
        if render_extent_change_requires_rerender(self.render.render_extent_px, desired) {
            self.render.render_extent_px = desired;
            self.render.invalidation.request_redraw();
        }
    }

    fn handle_viewport_secondary_context_menu(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
        sample: SecondaryPointerSample,
    ) {
        if sample.pressed {
            self.scene_ui.viewport_secondary_gesture_moved_since_press = false;
        }

        // Any camera motion suppresses the context menu, even below egui's drag threshold.
        if sample.released && !sample.pressed && sample.motion.length_sq() > f32::EPSILON {
            self.scene_ui.viewport_secondary_gesture_moved_since_press = true;
        }
        let suppress_context_menu = response.secondary_clicked()
            && self.scene_ui.viewport_secondary_gesture_moved_since_press;
        if !suppress_context_menu {
            self.handle_viewport_context_menu(ctx, response);
        }
        if sample.released {
            self.scene_ui.viewport_secondary_gesture_moved_since_press = false;
        }
    }

    /// Modified middle clicks manage per-layer visibility; true means consumed.
    fn handle_viewport_middle_click_modifiers(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
    ) -> bool {
        if !response.clicked_by(egui::PointerButton::Middle) {
            return false;
        }
        let modifiers = ctx.input(|input| input.modifiers);
        if modifiers.command && modifiers.shift {
            self.restore_last_hidden_layer(ctx);
        } else if modifiers.command {
            self.hide_layer_under_cursor(response, ctx);
        } else if modifiers.shift {
            self.toggle_layer_translucency_under_cursor(response, ctx);
        } else {
            return false;
        }
        true
    }

    fn update_viewport_orbit_gesture(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
        pan_drag_active: bool,
        sample: SecondaryPointerSample,
    ) -> bool {
        let secondary_press_owned =
            sample.down && !sample.pressed && response.is_pointer_button_down_on();
        let orbit_drag_active = viewport_orbit_drag_active(
            pan_drag_active,
            sample.down,
            self.ui.viewport_orbit_cursor_grabbed,
            secondary_press_owned.then_some(sample.motion),
        );
        if (pan_drag_active || orbit_drag_active) && sample.motion.length_sq() > f32::EPSILON {
            self.scene_ui.viewport_secondary_gesture_moved_since_press = true;
        }
        if orbit_drag_active {
            self.grab_viewport_orbit_cursor(ctx);
        } else {
            self.release_viewport_orbit_cursor(ctx);
        }
        orbit_drag_active
    }

    fn viewport_focus_pick(&self, response: &egui::Response) -> Option<Vec3> {
        let requested = (self.persistence.settings.double_click_resets_camera
            && response.double_clicked())
            || response.clicked_by(egui::PointerButton::Middle);
        if !requested {
            return None;
        }
        let camera = self.render.camera.as_ref()?;
        let scene = self.document.scene.as_ref()?;
        let pointer = response.interact_pointer_pos()?;
        pick_scene_point(camera, response.rect, pointer, scene)
    }

    /// Route one frame of viewport input: context menu, modified middle clicks, tools, selection, focus, pan, orbit and wheel.
    pub(super) fn handle_viewport_input(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
        viewport_rect: egui::Rect,
        gizmo_click: bool,
    ) {
        let secondary_pointer = secondary_pointer_sample(ctx);
        let pan_drag_active = viewport_pan_drag_active(ctx, response);
        let orbit_drag_active =
            self.update_viewport_orbit_gesture(ctx, response, pan_drag_active, secondary_pointer);
        // Latch movement before egui's context-menu recognizer sees the release.
        self.handle_viewport_secondary_context_menu(ctx, response, secondary_pointer);

        if self.handle_viewport_middle_click_modifiers(ctx, response) {
            return;
        }

        let scene_pick = self.viewport_focus_pick(response);

        // Modified wheel changes brush settings only while Sculpt is idle.
        let sculpt_wheel_used = self.adjust_sculpt_brush_from_wheel(ctx, response);

        // An armed sculpt brush owns primary gestures ahead of mesh selection.
        if self.handle_sculpt_drag(ctx, response, pan_drag_active) {
            if response.hovered() && !sculpt_wheel_used {
                if let Some(camera) = self.render.camera.as_mut() {
                    if update_camera_from_scroll(
                        camera,
                        ctx,
                        viewport_rect,
                        &self.persistence.settings,
                    ) {
                        self.request_camera_repaint(ctx);
                    }
                }
            }
            return;
        }

        if self.track_mesh_selection_drag(ctx, response, viewport_rect, pan_drag_active) {
            return;
        }

        // Single-click face picks belong to the Edit Mesh tab's un-armed tool.
        if self.tools.editor_tab == overlay::EditorTab::EditMesh
            && !gizmo_click
            && !self.document.edit_mode.lasso_armed()
            && response.clicked_by(egui::PointerButton::Primary)
            && !response.dragged()
            && self.handle_primary_face_selection_click(ctx, response)
        {
            return;
        }

        let Some(camera) = self.render.camera.as_mut() else {
            return;
        };

        if let Some(target) = scene_pick {
            camera.focus_on(target);
            self.request_camera_repaint(ctx);
            return;
        }

        if response.double_clicked() {
            return;
        }

        let mut changed = false;
        let viewport_size = viewport_rect.size();

        if pan_drag_active {
            pan_camera_from_drag(camera, secondary_pointer.motion, viewport_size);
            changed = true;
        }

        if orbit_drag_active
            && orbit_camera_from_drag(
                camera,
                secondary_pointer.motion,
                viewport_size,
                self.persistence.settings.orbit_sensitivity(),
            )
        {
            changed = true;
        }

        if response.hovered() && !sculpt_wheel_used {
            changed |=
                update_camera_from_scroll(camera, ctx, viewport_rect, &self.persistence.settings);
        }

        if changed {
            self.request_camera_repaint(ctx);
        }
    }

    /// Start a primary-drag marquee during an edit session. Clear the stored drag when no primary drag or stop is present.
    pub(super) fn begin_mesh_selection_drag(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
        pan_drag_active: bool,
    ) {
        let drag_allowed = self.document.edit_mode.has_active_session()
            && self.tools.editor_tab == overlay::EditorTab::EditMesh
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
}

#[cfg(test)]
mod tests;
