//! Measurement tests: ruler placement, projections, and measurement input handling.

use std::sync::Arc;

use eframe::egui;
use glam::Vec3;
use occluview_core::{Camera, CameraProjection};

use super::*;
use crate::app::test_support::{named_scene, test_app};
use crate::contact::state::ContactPair;
use crate::measure::ruler::LinePlacement;
use crate::measure::tool::{RulerAnchorRef, RulerEndpoint};
use crate::settings::RulerLineAngle;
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
        assert_dragged_line_end_angle(setting, modifiers, expected_end, tolerance);
    }
}

fn assert_dragged_line_end_angle(
    setting: RulerLineAngle,
    modifiers: egui::Modifiers,
    expected_end: Vec3,
    tolerance: f32,
) {
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 480.0));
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
    run_ruler_drag_frame(
        &ctx,
        viewport,
        vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::PointerMoved(press_at),
            egui::Event::PointerButton {
                pos: press_at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers,
            },
        ],
        press_at,
        &mut scene,
    );
    run_ruler_drag_frame(
        &ctx,
        viewport,
        vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::PointerMoved(target),
        ],
        target,
        &mut scene,
    );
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

fn run_ruler_drag_frame(
    ctx: &egui::Context,
    viewport: egui::Rect,
    events: Vec<egui::Event>,
    pointer: egui::Pos2,
    scene: &mut SceneContext<'_>,
) {
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events,
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
            scene.continue_ruler_drag(&response, pointer, ui.ctx());
        },
    )
    .drop_without_applying_deltas();
}

#[test]
fn pointer_over_the_contact_bar_is_not_bare_viewport() {
    let mut app = test_app("measure-contact-bar");
    let model = named_scene("jaw", 0.0);
    let layer_id = model.meshes()[0].id();
    app.workspace.scenes[0].document.scene = Some(Arc::new(model));
    let ctx = egui::Context::default();
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 480.0));
    let scene = app.active_context().expect("scene");
    scene.tools.contacts.open(ContactPair {
        subject: layer_id,
        antagonist: layer_id,
    });
    let bar = scene.scene_contact_bar_rect(&ctx, viewport);
    assert!(!scene.pointer_on_bare_viewport(&ctx, viewport, bar.center()));
    // Bottom left: the bottom right corner holds the axis gizmo.
    assert!(scene.pointer_on_bare_viewport(
        &ctx,
        viewport,
        egui::pos2(viewport.min.x + 16.0, viewport.max.y - 16.0)
    ));
}

#[test]
fn dragging_a_ruler_anchor_keeps_the_grabbing_cursor() {
    let ctx = egui::Context::default();
    let mut app = crate::app::OccluViewApp::new_for_tests(ctx.clone());
    app.workspace.scenes[0].document.scene = Some(Arc::new(named_scene("jaw", 0.0)));
    let camera = camera();
    app.workspace.scenes[0].render.camera = Some(camera);
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 480.0));
    {
        let scene = app.active_context().expect("scene");
        scene.tools.measure.arm(MeasureMode::Ruler);
        scene.tools.measure.place_ruler_point(Vec3::ZERO);
        scene
            .tools
            .measure
            .place_ruler_point(Vec3::new(3.0, 0.0, 0.0));
    }
    let anchor = project_world_to_viewport(&camera, viewport, Vec3::ZERO)
        .expect("ruler anchor projects")
        .0;
    let mut dragging = None;
    let output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            focused: true,
            events: vec![
                egui::Event::PointerMoved(anchor),
                egui::Event::PointerButton {
                    pos: anchor,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
            let render_ctx = ui.ctx().clone();
            let mut scene = app.active_context().expect("scene");
            scene.show_measure_tool_overlay(ui, &response, false, &render_ctx);
            dragging = scene.tools.measure.dragged_ruler_anchor();
        },
    );

    assert!(dragging.is_some(), "the press must grab the ruler anchor");
    assert_eq!(
        output.platform_output.cursor_icon,
        egui::CursorIcon::Grabbing
    );
    output.drop_without_applying_deltas();
}

#[test]
fn axis_gizmo_is_not_bare_viewport() {
    let ctx = egui::Context::default();
    let mut app = crate::app::OccluViewApp::new_for_tests(ctx.clone());
    app.workspace.scenes[0].document.scene = Some(Arc::new(named_scene("jaw", 0.0)));
    let camera = camera();
    app.workspace.scenes[0].render.camera = Some(camera);
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 480.0));
    let scene = app.active_context().expect("scene");
    let center = crate::viewer::axis_gizmo::axis_gizmo_footprint_for(viewport, None).center();
    let forward = camera.view_direction();
    let up = camera.view_up();
    let right = forward.cross(up).normalize_or_zero();
    let axis = occluview_core::CameraAxisView::PositiveY.direction();
    let projected = egui::vec2(axis.dot(right), -axis.dot(up));
    let endpoint = center + projected * 36.0;
    assert!(
        !scene.pointer_on_bare_viewport(&ctx, viewport, endpoint),
        "an axis-gizmo endpoint is painted tool chrome, not the bare viewport"
    );
}
