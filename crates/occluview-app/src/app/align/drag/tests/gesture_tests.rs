//! Align drag gesture tests: pointer constraints, camera projection, and drag state transitions.

use std::sync::Arc;

use eframe::egui;
use glam::{Affine3A, Quat, Vec3};
use occluview_core::{Camera, Mesh, Scene, SceneMesh, SceneMeshId, Vertex};

use crate::align::drag::{mm_per_pixel, screen_delta_to_world};
use crate::align::panel::AlignTab;
use crate::app::OccluViewApp;
use crate::app::app_test_support::{push_named_layer, test_app};
use crate::viewer::project_world_to_viewport;

use super::frame_camera;

struct DragFixture {
    app: OccluViewApp,
    layer: SceneMeshId,
    ctx: egui::Context,
    viewport: egui::Rect,
    press_at: egui::Pos2,
    modifiers: egui::Modifiers,
    viewport_id: egui::Id,
    target: Vec3,
}

fn drag_fixture(name: &str) -> DragFixture {
    let mesh = Mesh::new(
        Some("jaw".to_string()),
        vec![
            Vertex::at(Vec3::new(0.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(40.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(0.0, 40.0, 0.0)),
        ],
        vec![0, 1, 2],
    )
    .expect("a triangle is a mesh");
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    let id = scene.meshes()[0].id();
    let mut app = test_app(name);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    let camera = frame_camera(&app);
    app.workspace.scenes[0].render.camera = Some(camera);
    app.workspace.scenes[0].tools.align.tool.arm();
    app.workspace.scenes[0].tools.align.tab = AlignTab::Manually;

    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
    let target = Vec3::new(30.0, 5.0, 0.0);
    let (press_at, _) = project_world_to_viewport(&camera, rect, target)
        .expect("a surface point must project into the viewport");
    let ctx = egui::Context::default();
    app.ui.repaint_ctx = ctx.clone();
    let modifiers = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    let viewport_id = egui::Id::new("align-raw-gesture-viewport");
    DragFixture {
        app,
        layer: id,
        ctx,
        viewport: rect,
        press_at,
        modifiers,
        viewport_id,
        target,
    }
}

const FIXTURE_CENTRE: Vec3 = Vec3::new(20.0, 20.0, 0.0);

fn pointer_button(pos: egui::Pos2, pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers,
    }
}

fn drive_frame(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    rect: egui::Rect,
    viewport_id: egui::Id,
    events: Vec<egui::Event>,
) -> bool {
    let raw = egui::RawInput {
        screen_rect: Some(rect),
        events,
        ..Default::default()
    };
    let mut consumed = false;
    ctx.run_ui(raw, |ui| {
        let response = ui.interact(rect, viewport_id, egui::Sense::click_and_drag());
        let frame_ctx = ui.ctx().clone();
        consumed = app
            .active_context()
            .expect("live test scene")
            .handle_align_drag(&response, &frame_ctx);
    })
    .drop_without_applying_deltas();
    consumed
}

fn expected_free_translation(camera: &Camera, viewport: egui::Rect, motion: egui::Vec2) -> Vec3 {
    let right = camera
        .view_direction()
        .cross(camera.view_up())
        .normalize_or_zero();
    let world_per_pixel = mm_per_pixel(camera.orthographic_height, viewport.height());
    screen_delta_to_world(motion, right, camera.view_up(), world_per_pixel)
}

#[test]
fn a_real_ctrl_drag_gesture_carries_the_pressed_point_about_the_centre() {
    let DragFixture {
        mut app,
        layer,
        ctx,
        viewport: rect,
        press_at,
        modifiers,
        viewport_id,
        target,
    } = drag_fixture("real-ctrl-drag-gesture");

    drive_frame(&mut app, &ctx, rect, viewport_id, vec![]);
    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::PointerMoved(press_at),
            pointer_button(press_at, true, modifiers),
            egui::Event::PointerMoved(press_at + egui::vec2(60.0, 20.0)),
        ],
    ));
    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::PointerButton {
                pos: press_at + egui::vec2(-120.0, -60.0),
                button: egui::PointerButton::Secondary,
                pressed: true,
                modifiers,
            },
            egui::Event::PointerMoved(press_at + egui::vec2(90.0, 40.0)),
        ],
    ));
    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::PointerMoved(press_at + egui::vec2(100.0, 45.0)),
        ],
    ));

    let drag = app.workspace.scenes[0]
        .tools
        .align
        .drag
        .expect("a Ctrl-drag over the surface must open a drag");
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene");
    let entry = scene
        .meshes()
        .iter()
        .find(|e| e.id() == layer)
        .expect("layer");
    let centre = entry.mesh.bbox().center();

    assert!(
        (drag.grab_local - target).length() < 0.5,
        "the grab stored {:?} but the operator pressed on {target:?}",
        drag.grab_local
    );

    let centre_world = entry.transform.transform_point3(centre);
    assert!(
        (centre_world - drag.start.transform_point3(centre)).length() < 1e-2,
        "the layer centre moved from {:?} to {centre_world:?}",
        drag.start.transform_point3(centre)
    );
    let pressed_world = entry.transform.transform_point3(drag.grab_local);
    let pressed_before = drag.start.transform_point3(drag.grab_local);
    assert!(
        (pressed_world - pressed_before).length() > 0.1,
        "the pressed surface point stayed at {pressed_before:?}"
    );
}

#[test]
fn a_coalesced_ctrl_press_move_release_turns_and_records_one_drag() {
    let DragFixture {
        mut app,
        layer,
        ctx,
        viewport: rect,
        press_at,
        modifiers,
        viewport_id,
        target,
    } = drag_fixture("coalesced-ctrl-drag");
    let moved_at = press_at + egui::vec2(60.0, 20.0);
    drive_frame(&mut app, &ctx, rect, viewport_id, vec![]);

    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::PointerMoved(press_at),
            pointer_button(press_at, true, modifiers),
            egui::Event::PointerMoved(moved_at),
            pointer_button(moved_at, false, modifiers),
        ],
    ));

    assert!(
        app.workspace.scenes[0].tools.align.drag.is_none(),
        "the release closes the drag"
    );
    let entry = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()
        .iter()
        .find(|entry| entry.id() == layer)
        .expect("jaw");
    assert!(
        (entry.transform.transform_point3(target) - target).length() > 0.1,
        "the pressed surface point must go with the cursor"
    );
    let centre = entry.mesh.bbox().center();
    assert!(
        (entry.transform.transform_point3(centre) - centre).length() < 1e-2,
        "Ctrl rotation must turn the scan in place"
    );
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 1);
}

#[test]
fn a_ctrl_press_ray_picks_and_turns_a_transformed_scan_in_place() {
    let DragFixture {
        mut app,
        layer,
        ctx,
        viewport: rect,
        modifiers,
        viewport_id,
        ..
    } = drag_fixture("transformed-ctrl-ray-pick");
    let pose = Affine3A::from_translation(Vec3::new(11.0, -7.0, 5.0))
        * Affine3A::from_quat(Quat::from_rotation_y(0.34) * Quat::from_rotation_x(-0.21));
    let mut scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .as_ref()
        .clone();
    scene
        .meshes_mut()
        .iter_mut()
        .find(|entry| entry.id() == layer)
        .expect("jaw")
        .transform = pose;
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    let camera = frame_camera(&app);
    app.workspace.scenes[0].render.camera = Some(camera);

    let target_local = Vec3::new(12.0, 12.0, 0.0);
    let target_world = pose.transform_point3(target_local);
    let (press_at, _) = project_world_to_viewport(&camera, rect, target_world)
        .expect("the transformed surface point projects into the viewport");
    drive_frame(&mut app, &ctx, rect, viewport_id, vec![]);
    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::PointerMoved(press_at),
            pointer_button(press_at, true, modifiers),
        ],
    ));

    let drag = app.workspace.scenes[0]
        .tools
        .align
        .drag
        .expect("the press ray opens a drag");
    assert_eq!(drag.layer, layer);
    assert!(
        (drag.grab_local - target_local).length() < 1e-2,
        "the press ray must recover the known local point: {:?} vs {:?}",
        drag.grab_local,
        target_local
    );
    let moved_at = press_at + egui::vec2(48.0, 26.0);
    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::PointerMoved(moved_at),
            pointer_button(moved_at, false, modifiers),
        ],
    ));

    let moved = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()
        .iter()
        .find(|entry| entry.id() == layer)
        .expect("jaw");
    assert_ne!(moved.transform, pose, "the Ctrl gesture must turn the scan");
    let centre = moved.mesh.bbox().center();
    assert!(
        (moved.transform.transform_point3(centre) - pose.transform_point3(centre)).length() < 1e-2,
        "the scan must turn about its own centre"
    );
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 1);
}

#[test]
fn a_surface_drag_can_release_outside_the_viewport() {
    let DragFixture {
        mut app,
        layer,
        ctx,
        viewport: rect,
        press_at,
        viewport_id,
        ..
    } = drag_fixture("outside-release-drag");
    drive_frame(&mut app, &ctx, rect, viewport_id, vec![]);
    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::PointerMoved(press_at),
            pointer_button(press_at, true, egui::Modifiers::NONE),
        ],
    ));
    assert!(app.workspace.scenes[0].tools.align.drag.is_some());

    let outside = egui::pos2(900.0, 700.0);
    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::PointerMoved(outside),
            pointer_button(outside, false, egui::Modifiers::NONE),
        ],
    ));
    assert!(app.workspace.scenes[0].tools.align.drag.is_none());
    assert_ne!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()[0]
            .transform,
        Affine3A::IDENTITY,
        "motion through release outside the viewport must be applied"
    );
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 1);
    assert_eq!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()[0]
            .id(),
        layer
    );
}

#[test]
fn a_surface_click_without_motion_keeps_the_landed_fit() {
    let DragFixture {
        mut app,
        ctx,
        viewport: rect,
        press_at,
        viewport_id,
        ..
    } = drag_fixture("align-grab-without-move");
    let mut scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .as_ref()
        .clone();
    let grabbed = scene.meshes()[0].id();
    let partner = push_named_layer(&mut scene, "partner", 500.0);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    app.workspace.scenes[0]
        .tools
        .align
        .tool
        .imply_pair(&[grabbed, partner]);
    app.active_context()
        .expect("live test scene")
        .mark_fitted_for_tests();
    app.workspace.scenes[0].tools.align.settings.show_deviation = true;
    drive_frame(&mut app, &ctx, rect, viewport_id, vec![]);
    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::PointerMoved(press_at),
            pointer_button(press_at, true, egui::Modifiers::NONE),
        ],
    ));
    assert!(app.workspace.scenes[0].tools.align.fitted.is_some());
    assert!(app.workspace.scenes[0].tools.align.settings.show_deviation);
    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![pointer_button(press_at, false, egui::Modifiers::NONE,)],
    ));
    assert!(app.workspace.scenes[0].tools.align.fitted.is_some());
    assert!(app.workspace.scenes[0].tools.align.settings.show_deviation);
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 0);
}

#[test]
fn an_automatically_tab_press_does_not_open_a_hand_drag() {
    let DragFixture {
        mut app,
        ctx,
        viewport: rect,
        press_at,
        viewport_id,
        ..
    } = drag_fixture("automatic-tab-press");
    app.workspace.scenes[0].tools.align.tab = AlignTab::Automatically;
    assert!(!drive_frame(&mut app, &ctx, rect, viewport_id, vec![]));
    assert!(!drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::PointerMoved(press_at),
            pointer_button(press_at, true, egui::Modifiers::NONE),
        ],
    ));
    assert!(app.workspace.scenes[0].tools.align.drag.is_none());
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 0);
}

/// The frame reports one final modifier state; only raw event order records a
/// mid-frame Ctrl change.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one test steps through the raw event order across two frames"
)]
fn modifier_changes_keep_raw_move_order_across_frames() {
    let DragFixture {
        mut app,
        ctx,
        viewport: rect,
        press_at,
        modifiers: ctrl,
        viewport_id,
        ..
    } = drag_fixture("translate-before-ctrl-same-batch");
    drive_frame(&mut app, &ctx, rect, viewport_id, vec![]);
    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::ModifiersChanged(egui::Modifiers::NONE),
            egui::Event::PointerMoved(press_at),
            pointer_button(press_at, true, egui::Modifiers::NONE),
        ],
    ));
    let drag = app.workspace.scenes[0]
        .tools
        .align
        .drag
        .expect("surface press opens drag");
    let camera = app.workspace.scenes[0].render.camera.expect("camera");
    let plain_motion = egui::vec2(16.0, 8.0);
    let turn_motion = egui::vec2(48.0, -18.0);
    let after_plain = press_at + plain_motion;
    let after_turn = after_plain + turn_motion;
    let expected_centre = drag.start.transform_point3(FIXTURE_CENTRE)
        + expected_free_translation(&camera, rect, plain_motion);
    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::PointerMoved(after_plain),
            egui::Event::ModifiersChanged(ctrl),
            egui::Event::PointerMoved(after_turn),
            pointer_button(after_turn, false, ctrl),
        ],
    ));
    let moved = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()[0]
        .transform;
    assert!(
        (moved.transform_point3(FIXTURE_CENTRE) - expected_centre).length() < 1e-2,
        "the first movement must translate before the later Ctrl turn"
    );
    assert_eq!(
        app.workspace.scenes[0].document.edit_mode.undo_len(),
        1,
        "the whole gesture is one undo step"
    );

    let DragFixture {
        mut app,
        ctx,
        viewport: rect,
        press_at,
        modifiers: ctrl,
        viewport_id,
        ..
    } = drag_fixture("ctrl-before-translation-same-batch");
    drive_frame(&mut app, &ctx, rect, viewport_id, vec![]);
    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::ModifiersChanged(ctrl),
            egui::Event::PointerMoved(press_at),
            pointer_button(press_at, true, ctrl),
        ],
    ));
    let drag = app.workspace.scenes[0]
        .tools
        .align
        .drag
        .expect("surface press opens drag");
    let camera = app.workspace.scenes[0].render.camera.expect("camera");
    let turn_motion = egui::vec2(46.0, 22.0);
    let plain_motion = egui::vec2(-14.0, 11.0);
    let after_turn = press_at + turn_motion;
    let after_plain = after_turn + plain_motion;
    let expected_centre = drag.start.transform_point3(FIXTURE_CENTRE)
        + expected_free_translation(&camera, rect, plain_motion);
    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::PointerMoved(after_turn),
            egui::Event::ModifiersChanged(egui::Modifiers::NONE),
            egui::Event::PointerMoved(after_plain),
            pointer_button(after_plain, false, egui::Modifiers::NONE),
        ],
    ));
    let moved = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()[0]
        .transform;
    assert!(
        (moved.transform_point3(FIXTURE_CENTRE) - expected_centre).length() < 1e-2,
        "the first Ctrl movement must turn in place before later translation"
    );
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 1);
}

#[test]
fn cancel_discards_an_open_ctrl_drag_and_records_only_the_restore() {
    let DragFixture {
        mut app,
        layer,
        ctx,
        viewport: rect,
        press_at,
        modifiers,
        viewport_id,
        ..
    } = drag_fixture("cancel-open-ctrl-drag");
    app.active_context()
        .expect("live test scene")
        .arm_align_tool(&ctx);
    app.workspace.scenes[0].tools.align.tab = AlignTab::Manually;
    drive_frame(&mut app, &ctx, rect, viewport_id, vec![]);
    let moved_at = press_at + egui::vec2(50.0, -16.0);
    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::PointerMoved(press_at),
            pointer_button(press_at, true, modifiers),
            egui::Event::PointerMoved(moved_at),
        ],
    ));
    assert!(app.workspace.scenes[0].tools.align.drag.is_some());
    let moved_pose = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()
        .iter()
        .find(|entry| entry.id() == layer)
        .expect("jaw")
        .transform;
    assert_ne!(moved_pose, Affine3A::IDENTITY);
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 0);

    app.active_context()
        .expect("live test scene")
        .cancel_align_session(&ctx);
    assert!(app.workspace.scenes[0].tools.align.drag.is_none());
    assert_eq!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()[0]
            .transform,
        Affine3A::IDENTITY
    );
    assert_eq!(
        app.workspace.scenes[0].document.edit_mode.undo_len(),
        1,
        "Cancel should have one restore entry, with no drag commit before it"
    );

    app.active_context()
        .expect("live test scene")
        .apply_history_navigation_now(false, &ctx);
    assert_eq!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()
            .iter()
            .find(|entry| entry.id() == layer)
            .expect("jaw")
            .transform,
        moved_pose,
        "one undo should cancel the Cancel"
    );
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 0);
}

#[test]
fn a_command_drag_turns_the_scan_about_its_centre() {
    let DragFixture {
        mut app,
        layer,
        ctx,
        viewport: rect,
        press_at,
        viewport_id,
        target,
        ..
    } = drag_fixture("command-drag-gesture");
    let command = egui::Modifiers {
        command: true,
        ..Default::default()
    };
    let start = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()
        .iter()
        .find(|entry| entry.id() == layer)
        .expect("jaw")
        .transform;
    drive_frame(&mut app, &ctx, rect, viewport_id, vec![]);
    let moved_at = press_at + egui::vec2(60.0, 20.0);

    assert!(drive_frame(
        &mut app,
        &ctx,
        rect,
        viewport_id,
        vec![
            egui::Event::PointerMoved(press_at),
            pointer_button(press_at, true, command),
            egui::Event::PointerMoved(moved_at),
            pointer_button(moved_at, false, command),
        ],
    ));

    assert!(
        app.workspace.scenes[0].tools.align.drag.is_none(),
        "the release closes the drag"
    );
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 1);
    let entry = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()
        .iter()
        .find(|entry| entry.id() == layer)
        .expect("jaw");
    let centre = entry.mesh.bbox().center();
    let centre_before = start.transform_point3(centre);
    let centre_after = entry.transform.transform_point3(centre);
    assert!(
        (centre_after - centre_before).length() < 1e-2,
        "a command drag must turn the scan about its centre"
    );
    let target_before = start.transform_point3(target);
    let target_after = entry.transform.transform_point3(target);
    assert!(
        (target_after - target_before).length() > 0.1,
        "the grabbed surface point must turn with the scan"
    );
}
