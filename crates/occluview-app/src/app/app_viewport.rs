use eframe::egui;
use glam::Vec2;
use occluview_core::Camera;

use crate::app_settings::{ScrollBehavior, Settings};

use super::{
    desired_render_extent_px, overlay, orbit_delta_from_drag, pick_scene_point,
    render_extent_change_requires_rerender, viewport_orbit_drag_active, viewport_pan_drag_active,
    zoom_factor_from_scroll, MeshSelectionDrag, SceneContext,
};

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
    let scroll = super::app_input::take_raw_point_wheel_delta_for_pan(ctx, behavior);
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

/// Apply wheel and pinch input: macOS pixel scroll pans when `scroll_behavior` is `Pan`, all other input zooms.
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

/// Zoom at `pointer` by wheel and pinch factors raised to `zoom_sensitivity`; invalid pinch factors are ignored.
pub(super) fn zoom_camera_from_wheel(
    camera: &mut Camera,
    ctx: &egui::Context,
    zoom_sensitivity: f32,
    viewport_rect: egui::Rect,
    pointer: egui::Pos2,
) -> bool {
    let wheel_zoom = zoom_factor_from_scroll(super::app_input::raw_wheel_delta(ctx).y);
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
    pub(super) fn grab_viewport_orbit_cursor(&mut self, ctx: &egui::Context) {
        if self.ui.viewport_orbit_cursor_grabbed {
            return;
        }
        self.set_viewport_orbit_cursor(ctx, true);
    }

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

    /// Track the viewport aspect and, past the rerender threshold, the render extent; invalid sizes are ignored.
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
        // Latch movement before egui's context-menu recogniser sees the release.
        self.handle_viewport_secondary_context_menu(ctx, response, secondary_pointer);

        if self.handle_viewport_middle_click_modifiers(ctx, response) {
            return;
        }

        let scene_pick = if (self.persistence.settings.double_click_resets_camera
            && response.double_clicked())
            || response.clicked_by(egui::PointerButton::Middle)
        {
            let camera = self.render.camera;
            let scene = self.document.scene.as_ref();
            response
                .interact_pointer_pos()
                .zip(camera)
                .zip(scene)
                .and_then(|((pointer, camera), scene)| {
                    pick_scene_point(&camera, response.rect, pointer, scene)
                })
        } else {
            None
        };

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

        if pan_drag_active {
            let pan_delta = secondary_pointer.motion;
            let viewport_size = viewport_rect.size();
            camera.pan_screen(
                Vec2::new(pan_delta.x, pan_delta.y),
                Vec2::new(viewport_size.x.max(1.0), viewport_size.y.max(1.0)),
            );
            changed = true;
        }

        if orbit_drag_active {
            if let Some(mut orbit_delta) =
                orbit_delta_from_drag(secondary_pointer.motion, viewport_rect.size())
            {
                let sensitivity = self.persistence.settings.orbit_sensitivity();
                orbit_delta.x *= sensitivity;
                orbit_delta.y *= sensitivity;
                camera.orbit_view_by(orbit_delta.x, orbit_delta.y);
                changed = true;
            }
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
mod tests {
    #![expect(clippy::float_cmp)] // Exact camera height equality asserts an unchanged or default height.

    use super::{pan_camera_from_point_scroll, zoom_camera_from_wheel};
    use crate::app_settings::ScrollBehavior;
    use eframe::egui;
    use occluview_core::Camera;

    #[test]
    fn projection_invalidates_when_viewport_aspect_changes_below_texture_threshold(
    ) -> anyhow::Result<()> {
        let ctx = egui::Context::default();
        let mut app = crate::app::OccluViewApp::new_for_tests(ctx);
        let mut scene = app
            .active_context()
            .ok_or_else(|| anyhow::anyhow!("active scene"))?;
        scene.set_scene(
            crate::app::app_test_support::named_scene("surface", 0.0),
            true,
        );
        scene.sync_render_extent(egui::vec2(1000.0, 700.0), 1.0);
        scene.render.invalidation.consume_redraw();
        let extent = scene.render.render_extent_px;
        let target = scene.render.camera.map(|camera| camera.target);
        scene.sync_render_extent(egui::vec2(1010.0, 700.0), 1.0);
        assert_eq!(
            scene.render.render_extent_px, extent,
            "small resizes retain the texture allocation"
        );
        assert!(
            scene.render.invalidation.redraw_pending(),
            "a changed viewport aspect must upload a new projection"
        );
        assert_eq!(scene.render.camera.map(|camera| camera.target), target);
        Ok(())
    }

    #[test]
    fn rendered_projection_matches_picking_after_resizing_and_texture_clamping(
    ) -> anyhow::Result<()> {
        let mut app = crate::app::OccluViewApp::new_for_tests(egui::Context::default());
        let mut scene = app
            .active_context()
            .ok_or_else(|| anyhow::anyhow!("active scene"))?;
        scene.set_scene(
            crate::app::app_test_support::named_scene("surface", 0.0),
            true,
        );
        let camera = scene
            .render
            .camera
            .ok_or_else(|| anyhow::anyhow!("camera"))?;
        let point = camera.target + glam::vec3(0.25, 0.25, 0.0);
        for size in [
            egui::vec2(1000.0, 700.0),
            egui::vec2(1010.0, 700.0),
            egui::vec2(496.0, 740.0),
            egui::vec2(1000.0, 740.0),
            egui::vec2(5120.0, 250.0),
        ] {
            scene.sync_render_extent(size, 1.0);
            let viewport = egui::Rect::from_min_size(egui::pos2(300.0, 60.0), size);
            let (picked, _) = crate::viewer::project_world_to_viewport(&camera, viewport, point)
                .ok_or_else(|| anyhow::anyhow!("pointer projection"))?;
            let clip = crate::viewer::build_proj_matrix(&camera, scene.render.viewport_aspect)
                * crate::viewer::build_view_matrix(&camera)
                * point.extend(1.0);
            let ndc = clip.truncate() / clip.w;
            let rendered = egui::pos2(
                viewport.left() + ndc.x.midpoint(1.0) * size.x,
                viewport.top() + (1.0 - ndc.y) * 0.5 * size.y,
            );
            assert!(
                rendered.distance(picked) < 0.01,
                "{size:?}: rendered {rendered:?}, picked {picked:?}"
            );
            assert_eq!(
                scene.render.camera.map(|camera| camera.target),
                Some(camera.target)
            );
        }
        let aspect = scene.render.viewport_aspect;
        let extent = scene.render.render_extent_px;
        for size in [
            egui::Vec2::ZERO,
            egui::vec2(f32::NAN, 500.0),
            egui::vec2(500.0, f32::INFINITY),
            egui::vec2(-5.0, 500.0),
        ] {
            scene.render.invalidation.consume_redraw();
            scene.sync_render_extent(size, 1.0);
            assert_eq!(scene.render.viewport_aspect.to_bits(), aspect.to_bits());
            assert_eq!(scene.render.render_extent_px, extent);
            assert!(!scene.render.invalidation.redraw_pending());
        }
        Ok(())
    }

    #[test]
    fn the_orbit_cursor_lock_and_release_are_one_decision() {
        assert_eq!(
            super::orbit_cursor_commands(true),
            (egui::CursorGrab::Locked, false),
            "a locked orbit hides the cursor while it owns it"
        );
        assert_eq!(
            super::orbit_cursor_commands(false),
            (egui::CursorGrab::None, true),
            "releasing the orbit shows the cursor again"
        );
    }

    fn camera_after_wheel(delta_y: f32, pointer: egui::Pos2) -> (bool, f32) {
        let ctx = egui::Context::default();
        let viewport_rect =
            egui::Rect::from_min_size(egui::pos2(100.0, 80.0), egui::vec2(800.0, 600.0));
        let input = egui::RawInput {
            screen_rect: Some(viewport_rect),
            events: vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, delta_y),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut camera = Camera::default();
        let mut changed = false;
        ctx.run_ui(input, |ui| {
            changed = zoom_camera_from_wheel(&mut camera, ui.ctx(), 1.0, viewport_rect, pointer);
        })
        .drop_without_applying_deltas();
        (changed, camera.orthographic_height)
    }

    fn camera_after_point_scroll(behavior: ScrollBehavior) -> (bool, Camera) {
        let ctx = egui::Context::default();
        let viewport_rect =
            egui::Rect::from_min_size(egui::pos2(100.0, 80.0), egui::vec2(800.0, 600.0));
        let input = egui::RawInput {
            screen_rect: Some(viewport_rect),
            events: vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, 40.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut camera = Camera::default();
        let mut changed = false;
        ctx.run_ui(input, |ui| {
            changed = pan_camera_from_point_scroll(&mut camera, ui.ctx(), viewport_rect, behavior);
            changed |= zoom_camera_from_wheel(
                &mut camera,
                ui.ctx(),
                1.0,
                viewport_rect,
                viewport_rect.center(),
            );
        })
        .drop_without_applying_deltas();
        (changed, camera)
    }

    #[test]
    fn pixel_scroll_setting_routes_viewport_input_to_pan_or_zoom() {
        let initial = Camera::default();
        let (pan_changed, panned) = camera_after_point_scroll(ScrollBehavior::Pan);
        assert!(pan_changed);
        assert_ne!(panned.target, initial.target);
        assert_eq!(panned.orthographic_height, initial.orthographic_height);

        let (zoom_changed, zoomed) = camera_after_point_scroll(ScrollBehavior::Zoom);
        assert!(zoom_changed);
        assert_eq!(zoomed.target, initial.target);
        assert!(zoomed.orthographic_height < initial.orthographic_height);
    }

    fn camera_after_pinch(gesture_factor: f32) -> (bool, f32) {
        let ctx = egui::Context::default();
        let viewport_rect =
            egui::Rect::from_min_size(egui::pos2(100.0, 80.0), egui::vec2(800.0, 600.0));
        let input = egui::RawInput {
            screen_rect: Some(viewport_rect),
            events: vec![egui::Event::Zoom(gesture_factor)],
            ..Default::default()
        };
        let mut camera = Camera::default();
        let mut changed = false;
        ctx.run_ui(input, |ui| {
            changed = zoom_camera_from_wheel(
                &mut camera,
                ui.ctx(),
                1.0,
                viewport_rect,
                egui::pos2(500.0, 380.0),
            );
        })
        .drop_without_applying_deltas();
        (changed, camera.orthographic_height)
    }

    #[test]
    fn trackpad_spread_pinch_zooms_in() {
        let (changed, height) = camera_after_pinch(1.25);
        assert!(changed && height < 100.0);
    }

    #[test]
    fn trackpad_together_pinch_zooms_out() {
        let (changed, height) = camera_after_pinch(0.8);
        assert!(changed && height > 100.0);
    }

    #[test]
    fn consumer_wheel_camera_uses_vertical_delta_and_preserves_direction() {
        let (inward_changed, inward_height) = camera_after_wheel(120.0, egui::pos2(500.0, 380.0));
        let (outward_changed, outward_height) =
            camera_after_wheel(-120.0, egui::pos2(500.0, 380.0));

        assert!(inward_changed && inward_height < 100.0);
        assert!(outward_changed && outward_height > 100.0);
    }

    #[test]
    fn consumer_wheel_camera_nan_is_ignored_without_change() {
        let initial_height = Camera::default().orthographic_height;

        let (changed, height) = camera_after_wheel(f32::NAN, egui::pos2(500.0, 380.0));

        assert!(!changed);
        assert_eq!(height, initial_height);
    }

    #[test]
    fn non_finite_point_scroll_does_not_report_a_camera_change() {
        let ctx = egui::Context::default();
        let viewport_rect =
            egui::Rect::from_min_size(egui::pos2(100.0, 80.0), egui::vec2(800.0, 600.0));
        let input = egui::RawInput {
            screen_rect: Some(viewport_rect),
            events: vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, f32::NAN),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut camera = Camera::default();
        let mut changed = true;
        ctx.run_ui(input, |ui| {
            changed = pan_camera_from_point_scroll(
                &mut camera,
                ui.ctx(),
                viewport_rect,
                ScrollBehavior::Pan,
            );
        })
        .drop_without_applying_deltas();
        assert!(!changed, "a non-finite delta must not report a camera change");
        assert_eq!(camera.target, Camera::default().target);
        assert_eq!(
            camera.orthographic_height,
            Camera::default().orthographic_height
        );
    }
}
