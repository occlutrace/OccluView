#![allow(clippy::expect_used, clippy::panic)]

use super::*;

/// A grab far outside the scan still turns it in place rather than freezing
/// the gesture or swinging it about a point at infinity.
#[test]
fn an_absurd_grab_still_produces_a_usable_step() {
    let (mut app, id, camera) = rig("absurd-grab");
    let drag = AlignDrag {
        layer: id,
        start: Affine3A::IDENTITY,
        grab_local: Vec3::splat(1.0e9),
    };
    let step = app
        .active_context()
        .expect("live test scene")
        .align_drag_step(drag, &camera, drag_frame(true))
        .expect("an absurd grab must still leave the gesture alive");
    assert!(step.is_finite(), "{step:?}");
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene");
    let centre = scene.meshes()[0].mesh.bbox_cached().center();
    let pinned = step.transform_point3(centre);
    assert!(
        (pinned - centre).length() < 1e-3,
        "the turn must leave the layer centre in place, but it moved {pinned:?} \
         away from {centre:?}"
    );
}

/// A layer that vanished mid-gesture refuses the step instead of panicking.
#[test]
fn a_step_for_a_missing_layer_produces_nothing() {
    let (mut app, id, camera) = rig("missing-layer");
    // Drop the scene out from under the open gesture.
    app.workspace.scenes[0].document.scene = None;
    let drag = AlignDrag {
        layer: id,
        start: Affine3A::IDENTITY,
        grab_local: Vec3::ZERO,
    };
    assert!(
        app.active_context()
            .expect("live test scene")
            .align_drag_step(drag, &camera, drag_frame(true))
            .is_none(),
        "a step with no scene must refuse rather than guess"
    );
}

/// A non-rotation frame is a translation and must not touch the rotation.
#[test]
fn a_plain_drag_step_translates_instead_of_turning() {
    let (mut app, id, camera) = rig("plain-drag");
    let drag = AlignDrag {
        layer: id,
        start: Affine3A::IDENTITY,
        grab_local: Vec3::new(5.0, 5.0, 5.0),
    };
    let step = app
        .active_context()
        .expect("live test scene")
        .align_drag_step(drag, &camera, drag_frame(false))
        .expect("a plain drag must produce a step");
    let rotation = Quat::from_mat3a(&step.matrix3);
    assert!(
        rotation.angle_between(Quat::IDENTITY) < 1e-4,
        "a plain drag must not rotate: {rotation:?}"
    );
}

/// The actual press ray must select the surface point the Ctrl turn carries
/// with the cursor, while the scan turns in place.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "One actual press-drag-release scenario keeps its UI setup and geometry assertions together."
)]
fn a_real_ctrl_drag_gesture_carries_the_pressed_point_about_the_centre() {
    use crate::align::align_panel::AlignTab;
    use occluview_core::{Mesh, Scene, SceneMesh, Vertex};
    use std::sync::Arc;

    /// A wide triangle, so a click lands well off the mesh centre.
    fn wide_scene() -> (Scene, SceneMeshId) {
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
        (scene, id)
    }

    let mut app = test_app("real-ctrl-drag-gesture");
    let (scene, id) = wide_scene();
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    let bbox = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .bbox();
    let camera = Camera::default().frame_occlusal(bbox, 45.0_f32.to_radians());
    app.workspace.scenes[0].render.camera = Some(camera);
    app.workspace.scenes[0].tools.align.tool.arm();
    app.workspace.scenes[0].tools.align.tab = AlignTab::Manually;

    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
    // A point on the surface, far from the centre at (20, 20, 0).
    let target = Vec3::new(30.0, 5.0, 0.0);
    let (press_at, _) = crate::viewer::project_world_to_viewport(&camera, rect, target)
        .expect("a surface point must project into the viewport");
    let modifiers = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    let viewport_id = egui::Id::new("gesture-viewport");

    // Frames share one egui Context so interaction state persists.
    let ctx = egui::Context::default();
    let mut frame = |events: Vec<egui::Event>| {
        let raw = egui::RawInput {
            screen_rect: Some(rect),
            events,
            ..Default::default()
        };
        ctx.run_ui(raw, |ui| {
            let response = ui.interact(rect, viewport_id, egui::Sense::click_and_drag());
            let frame_ctx = ui.ctx().clone();
            app.active_context()
                .expect("live test scene")
                .handle_align_drag(&response, &frame_ctx);
        })
        .drop_without_applying_deltas();
    };

    // Frame 0: register the viewport widget so egui can hit-test the press.
    frame(vec![]);
    // Frame 1 delivers press and move together; the grab must come from the
    // press position, not from the frame's final pointer position.
    frame(vec![
        egui::Event::ModifiersChanged(modifiers),
        egui::Event::PointerMoved(press_at),
        egui::Event::PointerButton {
            pos: press_at,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers,
        },
        egui::Event::PointerMoved(press_at + egui::vec2(60.0, 20.0)),
    ]);
    // Frame 2: a secondary press lands elsewhere. egui keeps a single
    // `press_origin` for every button, so this is what would displace the
    // grab if it read that shared slot.
    frame(vec![
        egui::Event::PointerButton {
            pos: press_at + egui::vec2(-120.0, -60.0),
            button: egui::PointerButton::Secondary,
            pressed: true,
            modifiers,
        },
        egui::Event::PointerMoved(press_at + egui::vec2(90.0, 40.0)),
    ]);
    // Frame 3: no button is being pressed now, so egui promotes the held
    // primary to a drag and the grab is resolved.
    frame(vec![
        egui::Event::ModifiersChanged(modifiers),
        egui::Event::PointerMoved(press_at + egui::vec2(100.0, 45.0)),
    ]);

    let Some(drag) = app.workspace.scenes[0].tools.align.drag else {
        panic!("a Ctrl-drag over the surface must open a drag");
    };
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene");
    let entry = scene.meshes().iter().find(|e| e.id() == id).expect("layer");
    let centre = entry.mesh.bbox_cached().center();

    // The grab must be the surface point under the cursor, not the centre.
    assert!(
        (drag.grab_local - target).length() < 0.5,
        "the grab stored {:?} but the operator pressed on {target:?}",
        drag.grab_local
    );

    // The scan turns in place, and the pressed point is what the turn moves.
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

/// A fast gesture can be delivered entirely in one egui frame. The raw
/// event stream must still open, move, and close one Ctrl turn of the point
/// under the press, with one history entry.
#[test]
fn a_coalesced_ctrl_press_move_release_turns_and_records_one_drag() {
    let (mut app, id, ctx, rect, press_at, modifiers, viewport_id, target) =
        drag_fixture("coalesced-ctrl-drag");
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
        .find(|entry| entry.id() == id)
        .expect("jaw");
    assert!(
        (entry.transform.transform_point3(target) - target).length() > 0.1,
        "the pressed surface point must go with the cursor"
    );
    let centre = entry.mesh.bbox_cached().center();
    assert!(
        (entry.transform.transform_point3(centre) - centre).length() < 1e-2,
        "Ctrl rotation must turn the scan in place"
    );
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 1);
}

/// The actual pointer path has to ray-pick in a transformed instance, not
/// just use a grab a unit test placed into `AlignDrag` itself.
#[test]
fn a_ctrl_press_ray_picks_and_turns_a_transformed_scan_in_place() {
    let (mut app, id, ctx, rect, _, modifiers, viewport_id, _) =
        drag_fixture("transformed-ctrl-ray-pick");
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
        .find(|entry| entry.id() == id)
        .expect("jaw")
        .transform = pose;
    app.workspace.scenes[0].document.scene = Some(std::sync::Arc::new(scene));
    let camera = Camera::default().frame_occlusal(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .bbox(),
        45.0_f32.to_radians(),
    );
    app.workspace.scenes[0].render.camera = Some(camera);

    let target_local = Vec3::new(12.0, 12.0, 0.0);
    let target_world = pose.transform_point3(target_local);
    let (press_at, _) = crate::viewer::project_world_to_viewport(&camera, rect, target_world)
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
    assert_eq!(drag.layer, id);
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
        .find(|entry| entry.id() == id)
        .expect("jaw");
    assert_ne!(moved.transform, pose, "the Ctrl gesture must turn the scan");
    let centre = moved.mesh.bbox_cached().center();
    assert!(
        (moved.transform.transform_point3(centre) - pose.transform_point3(centre)).length() < 1e-2,
        "the scan must turn about its own centre"
    );
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 1);
}

/// Once a surface press owns a drag, moving and releasing outside the
/// viewport still belongs to the align gesture rather than to the camera.
#[test]
fn a_surface_drag_can_release_outside_the_viewport() {
    let (mut app, id, ctx, rect, press_at, _modifiers, viewport_id, _) =
        drag_fixture("outside-release-drag");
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
        id
    );
}

/// Pressing and releasing without motion starts no edit, so an already
/// landed fit remains valid until the operator actually changes the pose.
#[test]
fn a_surface_click_without_motion_keeps_the_landed_fit() {
    let (mut app, _, ctx, rect, press_at, _modifiers, viewport_id, _) =
        drag_fixture("align-grab-without-move");
    // A fit is about a pair, so the grabbed scan needs a partner; it stands
    // well clear of the press.
    let mut scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .as_ref()
        .clone();
    let grabbed = scene.meshes()[0].id();
    let partner = crate::app::app_test_support::push_named_layer(&mut scene, "partner", 500.0);
    app.workspace.scenes[0].document.scene = Some(std::sync::Arc::new(scene));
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

/// The final `InputState::modifiers` value applies to the whole egui pass,
/// not to each event in order. Replaying a move before and after Ctrl changes
/// must therefore start from the modifier state held by the previous frame.
#[test]
fn modifier_changes_keep_raw_move_order_across_frames() {
    // Plain translation, then Ctrl rotation in one batch that ends with
    // Ctrl down. Its first move must still translate the scan, centre and all.
    let (mut app, _, ctx, rect, press_at, ctrl, viewport_id, _) =
        drag_fixture("translate-before-ctrl-same-batch");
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
    assert_ne!(app.workspace.scenes[0].document.edit_mode.undo_len(), 0);

    // The reverse ordering starts with Ctrl down, then releases it before
    // the second move in a batch whose final modifiers are NONE.
    let (mut app, _, ctx, rect, press_at, ctrl, viewport_id, _) =
        drag_fixture("ctrl-before-translation-same-batch");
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

/// Cancel discards the open gesture before restoring the session snapshot.
/// The restoration is one undoable cancellation entry; undoing it recovers
/// the pose the active drag had reached.
#[test]
fn cancel_discards_an_open_ctrl_drag_and_records_only_the_restore() {
    let (mut app, id, ctx, rect, press_at, modifiers, viewport_id, _) =
        drag_fixture("cancel-open-ctrl-drag");
    app.active_context()
        .expect("live test scene")
        .arm_align_tool(&ctx);
    app.workspace.scenes[0].tools.align.tab = crate::align::align_panel::AlignTab::Manually;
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
        .find(|entry| entry.id() == id)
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
            .find(|entry| entry.id() == id)
            .expect("jaw")
            .transform,
        moved_pose,
        "one undo should cancel the Cancel"
    );
    assert_eq!(app.workspace.scenes[0].document.edit_mode.undo_len(), 0);
}
