//! Viewport camera tests: point wheel pan, wheel zoom, and camera height changes.

#![expect(
    clippy::float_cmp,
    reason = "Exact camera height equality asserts an unchanged or default height."
)]

use eframe::egui;
use glam::vec3;
use occluview_core::Camera;
use occluview_render::{camera_ortho_proj_matrix, camera_view_matrix};

use crate::app::OccluViewApp;
use crate::app::app_test_support::named_scene;
use crate::settings::ScrollBehavior;
use crate::viewer::project_world_to_viewport;

use super::{pan_camera_from_drag, pan_camera_from_point_scroll, zoom_camera_from_wheel};

#[test]
fn projection_invalidates_when_viewport_aspect_changes_below_texture_threshold()
-> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let mut app = OccluViewApp::new_for_tests(ctx);
    let mut scene = app
        .active_context()
        .ok_or_else(|| anyhow::anyhow!("active scene"))?;
    scene.set_scene(named_scene("surface", 0.0), true);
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
fn rendered_projection_matches_picking_after_resizing_and_texture_clamping() -> anyhow::Result<()> {
    let mut app = OccluViewApp::new_for_tests(egui::Context::default());
    let mut scene = app
        .active_context()
        .ok_or_else(|| anyhow::anyhow!("active scene"))?;
    scene.set_scene(named_scene("surface", 0.0), true);
    let camera = scene
        .render
        .camera
        .ok_or_else(|| anyhow::anyhow!("camera"))?;
    let point = camera.target + vec3(0.25, 0.25, 0.0);
    for size in [
        egui::vec2(1000.0, 700.0),
        egui::vec2(1010.0, 700.0),
        egui::vec2(496.0, 740.0),
        egui::vec2(1000.0, 740.0),
        egui::vec2(5120.0, 250.0),
    ] {
        scene.sync_render_extent(size, 1.0);
        let viewport = egui::Rect::from_min_size(egui::pos2(300.0, 60.0), size);
        let (picked, _) = project_world_to_viewport(&camera, viewport, point)
            .ok_or_else(|| anyhow::anyhow!("pointer projection"))?;
        let clip = camera_ortho_proj_matrix(&camera, scene.render.viewport_aspect)
            * camera_view_matrix(&camera)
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
    let (outward_changed, outward_height) = camera_after_wheel(-120.0, egui::pos2(500.0, 380.0));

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
        changed =
            pan_camera_from_point_scroll(&mut camera, ui.ctx(), viewport_rect, ScrollBehavior::Pan);
    })
    .drop_without_applying_deltas();
    assert!(
        !changed,
        "a non-finite delta must not report a camera change"
    );
    assert_eq!(camera.target, Camera::default().target);
    assert_eq!(
        camera.orthographic_height,
        Camera::default().orthographic_height
    );
}

#[test]
fn invalid_pinch_factors_are_ignored_without_camera_change() {
    let initial_height = Camera::default().orthographic_height;

    for factor in [f32::NAN, f32::INFINITY, 0.0, -1.0] {
        let (changed, height) = camera_after_pinch(factor);
        assert!(!changed, "pinch factor {factor} must not zoom");
        assert_eq!(height, initial_height);
    }
}

#[test]
fn a_stationary_or_non_finite_drag_pan_reports_no_camera_change() {
    let mut camera = Camera::default();
    let before = camera.target;
    let viewport = egui::vec2(800.0, 600.0);

    assert!(!pan_camera_from_drag(
        &mut camera,
        egui::Vec2::ZERO,
        viewport
    ));
    assert_eq!(camera.target, before);
    assert!(!pan_camera_from_drag(
        &mut camera,
        egui::vec2(f32::NAN, 0.0),
        viewport
    ));
    assert_eq!(camera.target, before);
    assert!(pan_camera_from_drag(
        &mut camera,
        egui::vec2(4.0, 0.0),
        viewport
    ));
    assert_ne!(camera.target, before);
}
