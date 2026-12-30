//! Sculpt dispatch tests: pointer clicks, stroke discard passes, and undo unit counts.

use eframe::egui;

use glam::Vec3;

use occluview_core::Camera;
use occluview_tools::test_support::SculptWorkerInput;

use super::super::test_support::{app_with_a_live_stroke, pump_sculpt_worker_until_idle};
use crate::sculpt::tool::SculptToolKind;

#[test]
fn a_pointer_click_creates_one_undo_unit_across_discard_passes() {
    let (mut app, _) = app_with_a_live_stroke("sculpt-pointer-discard");
    app.workspace.scenes[0].tools.sculpt.stroke = None;
    app.workspace.scenes[0].document.unsaved_sculpt_stroke = false;
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    app.workspace.scenes[0].render.camera = Some(Camera {
        target: Vec3::new(0.0, 0.0, 4.0),
        orientation: Some(glam::Quat::IDENTITY),
        distance: 20.0,
        orthographic_height: 20.0,
        near: 0.0,
        far: 100.0,
        ..Camera::default()
    });
    app.workspace.scenes[0]
        .tools
        .sculpt
        .worker
        .as_ref()
        .expect("worker")
        .set_queue_paused_for_tests(true);
    let ctx = app.ui.repaint_ctx.clone();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let mut ownership = Vec::new();
    let output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![
                egui::Event::PointerMoved(viewport.center()),
                egui::Event::PointerButton {
                    pos: viewport.center(),
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos: viewport.center(),
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
            ownership.push(
                app.active_context()
                    .expect("live test scene")
                    .handle_sculpt_drag(ui.ctx(), &response, false),
            );
            if ui.ctx().current_pass_index() == 0 {
                ui.ctx().request_discard("exercise pointer replay");
            }
        },
    );
    assert_eq!(output.platform_output.num_completed_passes, 2);
    output.drop_without_applying_deltas();
    // Raw button events belong to the first pass; the next pass has no click.
    assert_eq!(ownership, [true, false]);
    assert!(
        app.workspace.scenes[0]
            .tools
            .sculpt
            .pending_presses
            .is_empty(),
        "replaying the frame must not enqueue another physical click"
    );
    app.workspace.scenes[0]
        .tools
        .sculpt
        .worker
        .as_ref()
        .expect("worker")
        .set_queue_paused_for_tests(false);
    pump_sculpt_worker_until_idle(&mut app);
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 1);
}

#[test]
fn a_held_brush_counts_frame_time_once_across_discard_passes() {
    let (mut app, _) = app_with_a_live_stroke("sculpt-dwell-discard");
    app.workspace.scenes[0].tools.sculpt.stroke = None;
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    app.workspace.scenes[0].render.camera = Some(Camera::default());
    app.workspace.scenes[0]
        .tools
        .sculpt
        .worker
        .as_ref()
        .expect("worker")
        .set_queue_paused_for_tests(true);
    let ctx = app.ui.repaint_ctx.clone();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            time: Some(0.0),
            events: vec![
                egui::Event::PointerMoved(viewport.center()),
                egui::Event::PointerButton {
                    pos: viewport.center(),
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
            assert!(
                app.active_context()
                    .expect("live test scene")
                    .handle_sculpt_drag(ui.ctx(), &response, false)
            );
        },
    )
    .drop_without_applying_deltas();
    let mut first_pass_hold = None;
    let output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            time: Some(0.001),
            predicted_dt: 0.001,
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
            assert!(
                app.active_context()
                    .expect("live test scene")
                    .handle_sculpt_drag(ui.ctx(), &response, false)
            );
            let hold = app.workspace.scenes[0]
                .tools
                .sculpt
                .stroke
                .as_ref()
                .expect("held stroke")
                .hold_seconds;
            if ui.ctx().current_pass_index() == 0 {
                assert!(hold > 0.0, "the first pass must advance brush dwell");
                first_pass_hold = Some(hold);
                ui.ctx().request_discard("exercise dwell replay");
            } else {
                assert!(
                    (hold - first_pass_hold.expect("first pass")).abs() < f32::EPSILON,
                    "a repeated UI pass must not advance physical brush dwell"
                );
            }
        },
    );
    assert_eq!(output.platform_output.num_completed_passes, 2);
    output.drop_without_applying_deltas();
}

/// One frame of sculpt input over a 400-point viewport.
fn drive_sculpt_frame(app: &mut crate::app::OccluViewApp, events: Vec<egui::Event>) {
    let ctx = app.ui.repaint_ctx.clone();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events,
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
            assert!(
                app.active_context()
                    .expect("live test scene")
                    .handle_sculpt_drag(ui.ctx(), &response, false)
            );
        },
    )
    .drop_without_applying_deltas();
}

#[test]
fn queued_endpoint_follows_a_camera_change() {
    let (mut app, _) = app_with_a_live_stroke("sculpt-pending-endpoint-camera");
    app.workspace.scenes[0].tools.sculpt.stroke = None;
    app.workspace.scenes[0].document.unsaved_sculpt_stroke = false;
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    app.workspace.scenes[0].tools.sculpt.pending_history = Some(false);
    app.workspace.scenes[0].render.camera = Some(Camera {
        target: Vec3::ZERO,
        orientation: Some(glam::Quat::IDENTITY),
        distance: 100.0,
        orthographic_height: 8.0,
        near: 0.1,
        far: 200.0,
        ..Camera::default()
    });
    let press = egui::pos2(200.0, 200.0);
    let moved = egui::pos2(210.0, 190.0);
    drive_sculpt_frame(
        &mut app,
        vec![
            egui::Event::PointerMoved(press),
            egui::Event::PointerButton {
                pos: press,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    assert_eq!(
        app.workspace.scenes[0].tools.sculpt.pending_presses.len(),
        1,
        "the press must wait behind the pending history step"
    );
    drive_sculpt_frame(&mut app, vec![egui::Event::PointerMoved(moved)]);
    {
        let pending = app.workspace.scenes[0]
            .tools
            .sculpt
            .pending_presses
            .front()
            .expect("queued press");
        assert!(pending.moved, "the pointer move records the endpoint");
        assert!(
            (pending.latest_step.direction[2] + 1.0).abs() < 1e-5,
            "fixture: the identity camera looks along -Z, got {:?}",
            pending.latest_step.direction
        );
    }
    let mut camera = app.workspace.scenes[0].render.camera.expect("test camera");
    camera.orientation = Some(glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
    app.workspace.scenes[0].render.camera = Some(camera);
    drive_sculpt_frame(&mut app, vec![egui::Event::PointerMoved(moved)]);
    let direction = app.workspace.scenes[0]
        .tools
        .sculpt
        .pending_presses
        .front()
        .expect("queued press")
        .latest_step
        .direction;
    assert!(
        (direction[0] + 1.0).abs() < 1e-5,
        "the endpoint ray must follow the camera to -X, got {direction:?}"
    );
    assert!(
        direction[1].abs() < 1e-5 && direction[2].abs() < 1e-5,
        "the rotated camera looks along -X with no Y or Z component, got {direction:?}"
    );
}

/// Press, move inside the viewport, leave it and release, each in its own frame.
fn drive_press_and_exit(app: &mut crate::app::OccluViewApp) {
    let press = egui::pos2(200.0, 200.0);
    let inside = egui::pos2(210.0, 190.0);
    let outside = egui::pos2(600.0, 600.0);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    drive_sculpt_frame(
        app,
        vec![egui::Event::PointerMoved(press), button(press, true)],
    );
    drive_sculpt_frame(app, vec![egui::Event::PointerMoved(inside)]);
    drive_sculpt_frame(app, vec![egui::Event::PointerMoved(outside)]);
    drive_sculpt_frame(app, vec![button(outside, false)]);
}

/// Drives frames until the queued press starts. A start waits for a later frame while the
/// paused worker holds its queue lock, so each frame begins once the worker is parked again.
fn drive_until_press_is_taken(app: &mut crate::app::OccluViewApp) {
    for _ in 0..200 {
        let worker = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        assert!(worker.wait_until_paused_for_tests(std::time::Duration::from_secs(2)));
        drive_sculpt_frame(app, Vec::new());
        if app.workspace.scenes[0]
            .tools
            .sculpt
            .pending_presses
            .is_empty()
        {
            break;
        }
    }
}

#[test]
fn leaving_after_the_endpoint_does_not_break_the_queued_segment() {
    let (mut app, _) = app_with_a_live_stroke("sculpt-pending-break-after-endpoint");
    app.workspace.scenes[0].tools.sculpt.stroke = None;
    app.workspace.scenes[0].document.unsaved_sculpt_stroke = false;
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    app.workspace.scenes[0].tools.sculpt.pending_history = Some(false);
    app.workspace.scenes[0].render.camera = Some(Camera {
        target: Vec3::ZERO,
        orientation: Some(glam::Quat::IDENTITY),
        distance: 100.0,
        orthographic_height: 8.0,
        near: 0.1,
        far: 200.0,
        ..Camera::default()
    });
    {
        let worker = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        worker.set_queue_paused_for_tests(true);
        assert!(
            worker.wait_until_paused_for_tests(std::time::Duration::from_secs(2)),
            "fixture: the test worker must block in the paused queue wait"
        );
    }
    drive_press_and_exit(&mut app);
    {
        let pending = app.workspace.scenes[0]
            .tools
            .sculpt
            .pending_presses
            .front()
            .expect("queued press");
        assert!(
            pending.moved,
            "fixture: the inside move records the endpoint"
        );
        assert!(
            pending.released,
            "fixture: the outside release ends the press"
        );
    }
    app.workspace.scenes[0].tools.sculpt.pending_history = None;
    drive_until_press_is_taken(&mut app);
    let trace = app.workspace.scenes[0]
        .tools
        .sculpt
        .worker
        .as_ref()
        .expect("worker")
        .queued_input_trace_for_tests();
    assert!(
        matches!(
            trace.as_slice(),
            [
                SculptWorkerInput::Ray { .. },
                SculptWorkerInput::Ray { .. },
                SculptWorkerInput::Finish
            ]
        ),
        "the in-viewport path from press to endpoint is continuous and no sample follows the exit, \
         so no break may precede the endpoint; got {trace:?}"
    );
}
