#![allow(clippy::expect_used)]

use crate::app::OccluViewApp;

use super::*;
use crate::app::app_test_support::{
    named_scene, push_named_layer, scene_names_for_context, test_app,
};
use glam::{Affine3A, Quat};
use occluview_core::Camera;
use std::sync::Arc;

fn rig(name: &str) -> (OccluViewApp, SceneMeshId, Camera) {
    let mut app = test_app(name);
    app.workspace.scenes[0].document.scene = Some(std::sync::Arc::new(named_scene("jaw", 0.0)));
    let id = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()[0]
        .id();
    let camera = frame_camera(&app);
    app.workspace.scenes[0].render.camera = Some(camera);
    (app, id, camera)
}

fn frame_camera(app: &OccluViewApp) -> Camera {
    Camera::default().frame_occlusal(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .bbox(),
        45.0_f32.to_radians(),
    )
}

fn drag_frame(turning: bool) -> DragFrame {
    DragFrame {
        viewport: egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0)),
        motion: egui::vec2(40.0, 0.0),
        turning,
    }
}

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
    use crate::align::panel::AlignTab;
    use occluview_core::{Mesh, Scene, SceneMesh, Vertex};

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
    let (press_at, _) = crate::viewer::project_world_to_viewport(&camera, rect, target)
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
    let world_per_pixel =
        crate::align::drag::mm_per_pixel(camera.orthographic_height, viewport.height());
    crate::align::drag::screen_delta_to_world(
        motion,
        right,
        camera.view_up(),
        world_per_pixel,
    )
}

#[test]
fn a_ctrl_drag_step_turns_the_scan_about_its_centre_for_every_constraint() {
    let mut steps = Vec::new();
    for constraint in [
        crate::align::drag::DragConstraint::Free,
        crate::align::drag::DragConstraint::ZOnly,
        crate::align::drag::DragConstraint::XyPlane,
    ] {
        let (mut app, id, _) = rig("ctrl-step-centre");
        app.workspace.scenes[0].tools.align.constraint = constraint;
        let pose = Affine3A::from_translation(Vec3::new(30.0, -12.0, 7.0))
            * Affine3A::from_quat(Quat::from_rotation_y(0.45));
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
            .expect("layer")
            .transform = pose;
        app.workspace.scenes[0].document.scene = Some(std::sync::Arc::new(scene));
        let mut camera = frame_camera(&app);
        camera.orbit_view_by(0.35, -0.2);
        app.workspace.scenes[0].render.camera = Some(camera);

        let grabbed_local = Vec3::new(0.75, 0.1, 0.0);
        let drag = AlignDrag {
            layer: id,
            start: pose,
            grab_local: grabbed_local,
        };
        let grabbed_world = pose.transform_point3(grabbed_local);
        let first_step = app
            .active_context()
            .expect("live test scene")
            .align_drag_step(drag, &camera, drag_frame(true))
            .expect("a Ctrl-drag over a live layer must produce a step");
        let scene = app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene");
        let entry = scene.meshes().iter().find(|e| e.id() == id).expect("layer");
        let centre_world = entry
            .transform
            .transform_point3(entry.mesh.bbox_cached().center());
        assert!(
            (first_step.transform_point3(centre_world) - centre_world).length() < 1e-3,
            "{constraint:?}: the scan must turn in place"
        );
        assert!(
            (first_step.transform_point3(grabbed_world) - grabbed_world).length() > 1e-3,
            "{constraint:?}: the grabbed point must go with the cursor"
        );
        steps.push(first_step);
    }
    for step in &steps[1..] {
        assert_eq!(
            *step, steps[0],
            "a translation chip changed the Ctrl-drag turn"
        );
    }
}

#[test]
fn a_ctrl_drag_step_keeps_the_ball_under_the_cursor() {
    let (mut app, id, mut camera) = rig("ctrl-step-follows-cursor");
    camera.orbit_view_by(0.35, -0.2);
    app.workspace.scenes[0].render.camera = Some(camera);
    let viewport = drag_frame(true).viewport;
    let bounds = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()[0]
        .mesh
        .bbox_cached();
    let radius = bounds.size().length() * 0.5;
    let view = camera.view_direction();
    let right = view.cross(camera.view_up()).normalize();
    let offset = egui::vec2(0.2, -0.1) * radius;
    let grabbed = bounds.center() + right * offset.x + camera.view_up() * offset.y
        - view * (radius * radius - offset.length_sq()).sqrt();
    let drag = AlignDrag {
        layer: id,
        start: Affine3A::IDENTITY,
        grab_local: grabbed,
    };
    let project = |point: Vec3| {
        crate::viewer::project_world_to_viewport(&camera, viewport, point)
            .expect("the point projects into the viewport")
            .0
    };
    let motion = egui::vec2(1.2, -0.9);
    let step = app
        .active_context()
        .expect("live test scene")
        .align_drag_step(
            drag,
            &camera,
            DragFrame {
                viewport,
                motion,
                turning: true,
            },
        )
        .expect("a Ctrl-drag over a live layer must produce a step");
    let landed = project(step.transform_point3(grabbed));
    assert!(
        (landed - (project(grabbed) + motion)).length() < 0.05,
        "the cursor went {motion:?} and the point of the ball went {:?}",
        landed - project(grabbed)
    );
}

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

#[test]
fn a_step_for_a_missing_layer_produces_nothing() {
    let (mut app, id, camera) = rig("missing-layer");
    app.workspace.scenes[0].document.scene =
        Some(std::sync::Arc::new(occluview_core::Scene::new()));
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
        "a step for a missing layer must refuse rather than guess"
    );
}

#[test]
fn a_step_without_a_scene_produces_nothing() {
    let (mut app, id, camera) = rig("missing-scene");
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

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "Keep the complete gesture and its state assertions in one regression scenario."
)]
fn changing_between_translation_and_tilt_turns_about_the_carried_centre() {
    let (mut app, id, mut camera) = rig("mixed-manual-gesture");
    camera.orbit_view_by(0.25, -0.18);
    app.workspace.scenes[0].render.camera = Some(camera);
    let pose = Affine3A::from_translation(Vec3::new(4.0, -2.0, 6.0))
        * Affine3A::from_quat(Quat::from_rotation_x(0.3));
    let drag = AlignDrag {
        layer: id,
        start: pose,
        grab_local: Vec3::new(0.75, 0.1, 0.0),
    };
    let centre_local = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()[0]
        .mesh
        .bbox_cached()
        .center();
    app.workspace.scenes[0].tools.align.drag = Some(drag);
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
        .expect("layer")
        .transform = pose;
    app.workspace.scenes[0].document.scene = Some(std::sync::Arc::new(scene));

    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
    let centre_before = pose.transform_point3(centre_local);
    let translation = app
        .active_context()
        .expect("live test scene")
        .align_drag_step(
            drag,
            &camera,
            DragFrame {
                viewport,
                motion: egui::vec2(12.0, -6.0),
                turning: false,
            },
        )
        .expect("plain movement step");
    app.active_context()
        .expect("live test scene")
        .nudge_align_layer(id, translation);
    let translated_scene = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene");
    let translated = translated_scene
        .meshes()
        .iter()
        .find(|entry| entry.id() == id)
        .expect("layer")
        .transform;
    let translated_centre = translated.transform_point3(centre_local);
    assert!(
        (translated_centre - centre_before - Vec3::from(translation.translation)).length() < 1e-3,
        "plain movement should carry the centre with the layer"
    );

    let rotation = app
        .active_context()
        .expect("live test scene")
        .align_drag_step(drag, &camera, drag_frame(true))
        .expect("Ctrl movement step");
    assert!(
        (rotation.transform_point3(translated_centre) - translated_centre).length() < 1e-3,
        "adding Ctrl should turn about the centre in its current pose"
    );
    app.active_context()
        .expect("live test scene")
        .nudge_align_layer(id, rotation);

    let after_rotation = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene");
    let turned = after_rotation
        .meshes()
        .iter()
        .find(|entry| entry.id() == id)
        .expect("layer")
        .transform;
    let turned_centre = turned.transform_point3(centre_local);
    assert!((turned_centre - translated_centre).length() < 1e-3);

    let next_translation = app
        .active_context()
        .expect("live test scene")
        .align_drag_step(
            drag,
            &camera,
            DragFrame {
                viewport,
                motion: egui::vec2(-5.0, 7.0),
                turning: false,
            },
        )
        .expect("plain movement after Ctrl");
    app.active_context()
        .expect("live test scene")
        .nudge_align_layer(id, next_translation);
    let moved_again = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene");
    let moved_pose = moved_again
        .meshes()
        .iter()
        .find(|entry| entry.id() == id)
        .expect("layer")
        .transform;
    let moved_centre = moved_pose.transform_point3(centre_local);
    assert!(
        (moved_centre - turned_centre - Vec3::from(next_translation.translation)).length() < 1e-3,
        "plain movement after Ctrl should carry the same centre"
    );

    let final_rotation = app
        .active_context()
        .expect("live test scene")
        .align_drag_step(drag, &camera, drag_frame(true))
        .expect("second Ctrl movement");
    assert!(
        (final_rotation.transform_point3(moved_centre) - moved_centre).length() < 1e-3,
        "a later Ctrl step should turn about the carried centre"
    );
}

#[test]
fn a_drag_that_returns_to_its_start_leaves_no_unsaved_mark_or_history_step() {
    let mut app = test_app("drag-round-trip");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let start = target.document.scene.as_ref().expect("scene").meshes()[0].transform;
    assert!(
        !target.document.has_unsaved_mesh_edits(),
        "fixture starts clean"
    );

    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: glam::Vec3::ZERO,
    });

    let out = Affine3A::from_translation(glam::Vec3::new(3.0, 0.0, 0.0));
    let back = Affine3A::from_translation(glam::Vec3::new(-3.0, 0.0, 0.0));
    target.nudge_align_layer(layer_id, out);
    assert!(
        target.document.has_unsaved_mesh_edits(),
        "an unreleased move is work the operator can see: the load guard reads this"
    );
    target.nudge_align_layer(layer_id, back);

    let acted = target.finish_align_drag();

    assert!(!acted, "a drag that ended where it started is not an edit");
    assert_eq!(
        target.document.scene.as_ref().expect("scene").meshes()[0].transform,
        start,
        "the pose is back where it began"
    );
    assert!(
        !target.document.has_unsaved_mesh_edits(),
        "nothing changed, so nothing may be reported as unsaved"
    );
    assert!(
        target.document.edit_mode.undo_layer_id().is_none(),
        "and no undo step may have been recorded"
    );
}

#[test]
fn a_drag_that_returns_to_its_start_keeps_edits_that_were_already_unsaved() {
    let mut app = test_app("drag-round-trip-prior-edits");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let start = target.document.scene.as_ref().expect("scene").meshes()[0].transform;
    target.document.mark_mesh_edits_unsaved(layer_id);
    assert!(
        target.document.has_unsaved_mesh_edits(),
        "fixture starts dirty"
    );

    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: glam::Vec3::ZERO,
    });
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(glam::Vec3::new(3.0, 0.0, 0.0)),
    );
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(glam::Vec3::new(-3.0, 0.0, 0.0)),
    );

    target.finish_align_drag();

    assert!(
        target.document.has_unsaved_mesh_edits(),
        "a drag that cancelled itself must not erase edits the layer already had"
    );
}

#[test]
fn a_drag_that_returns_to_its_start_keeps_another_layers_unsaved_edits() {
    let mut app = test_app("drag-round-trip-other-layer");
    let mut target = app.active_context().expect("test scene");
    let mut scene = named_scene("scene-a", 0.0);
    let other_id = push_named_layer(&mut scene, "scene-b", 20.0);
    target.document.scene = Some(Arc::new(scene));
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let start = target.document.scene.as_ref().expect("scene").meshes()[0].transform;
    target.document.mark_mesh_edits_unsaved(other_id);

    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: glam::Vec3::ZERO,
    });
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(glam::Vec3::new(3.0, 0.0, 0.0)),
    );
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(glam::Vec3::new(-3.0, 0.0, 0.0)),
    );

    target.finish_align_drag();

    assert!(
        target.document.has_unsaved_mesh_edits(),
        "the other layer's unsaved work must survive the round-trip drag"
    );
    assert_eq!(scene_names_for_context(&target).len(), 2);
}

#[test]
fn a_drag_that_ends_somewhere_else_is_still_one_undoable_unsaved_edit() {
    let mut app = test_app("drag-real-move");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let start = target.document.scene.as_ref().expect("scene").meshes()[0].transform;

    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: glam::Vec3::ZERO,
    });
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(glam::Vec3::new(4.0, 0.0, 0.0)),
    );
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(glam::Vec3::new(1.0, 0.0, 0.0)),
    );
    let ended = target.document.scene.as_ref().expect("scene").meshes()[0].transform;
    assert_ne!(ended, start, "fixture: the scan ended somewhere else");

    assert!(target.finish_align_drag(), "a real move is a recorded edit");
    assert!(
        target.document.has_unsaved_mesh_edits(),
        "a move the operator kept is unsaved work"
    );
    assert_eq!(
        target.document.scene.as_ref().expect("scene").meshes()[0].transform,
        ended,
        "the pose the operator released on is the one that stays"
    );

    target.apply_history_navigation_now(false, &egui::Context::default());

    assert_eq!(
        target.document.scene.as_ref().expect("scene").meshes()[0].transform,
        start,
        "one Ctrl+Z returns the whole gesture"
    );
}

#[test]
fn a_round_trip_drag_does_not_clear_work_committed_mid_gesture() {
    let mut app = test_app("drag-round-trip-mid-gesture");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let start = target.document.scene.as_ref().expect("scene").meshes()[0].transform;

    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: glam::Vec3::ZERO,
    });

    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(glam::Vec3::new(3.0, 0.0, 0.0)),
    );
    assert!(target.document.has_unsaved_mesh_edits());

    target.document.mark_mesh_edits_unsaved(layer_id);

    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(glam::Vec3::new(-3.0, 0.0, 0.0)),
    );
    assert_eq!(
        target.document.scene.as_ref().expect("scene").meshes()[0].transform,
        start,
        "fixture: the pose is back where it began"
    );

    target.finish_align_drag();

    assert!(
        target.document.has_unsaved_mesh_edits(),
        "an edit that landed during the gesture must still be unsaved work"
    );
}

#[test]
fn a_second_nudge_does_not_forget_a_mid_gesture_commit() {
    let mut app = test_app("drag-round-trip-refreshed-witness");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let start = target.document.scene.as_ref().expect("scene").meshes()[0].transform;

    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: glam::Vec3::ZERO,
    });

    let out = Affine3A::from_translation(glam::Vec3::new(3.0, 0.0, 0.0));
    target.nudge_align_layer(layer_id, out);
    target.document.mark_mesh_edits_unsaved(layer_id);
    target.nudge_align_layer(layer_id, out);
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(glam::Vec3::new(-6.0, 0.0, 0.0)),
    );
    assert_eq!(
        target.document.scene.as_ref().expect("scene").meshes()[0].transform,
        start,
        "fixture: the pose is back where it began"
    );

    target.finish_align_drag();

    assert!(
        target.document.has_unsaved_mesh_edits(),
        "an edit that landed mid-gesture must survive however many nudges followed it"
    );
}

#[test]
fn an_unreleased_drag_does_not_enter_the_committed_edit_set() {
    let mut app = test_app("drag-provisional-separation");
    let mut target = app.active_context().expect("test scene");
    target.document.scene = Some(Arc::new(named_scene("scene-a", 0.0)));
    let layer_id = target.document.scene.as_ref().expect("scene").meshes()[0].id();
    let start = target.document.scene.as_ref().expect("scene").meshes()[0].transform;

    target.tools.align.drag = Some(AlignDrag {
        layer: layer_id,
        start,
        grab_local: glam::Vec3::ZERO,
    });
    target.nudge_align_layer(
        layer_id,
        Affine3A::from_translation(glam::Vec3::new(2.0, 0.0, 0.0)),
    );

    assert!(
        target.document.has_unsaved_mesh_edits(),
        "an unreleased move is work: the guards must still see it"
    );
    assert!(
        !target.document.unsaved_edit_layer_ids.contains(&layer_id),
        "but it is not a committed edit, so it must stay out of the set: a set \
         cannot tell the gesture's own mark from work that landed mid-drag"
    );

    target.finish_align_drag();

    assert!(
        target.document.unsaved_edit_layer_ids.contains(&layer_id),
        "releasing the gesture commits it into the set"
    );
}

#[test]
fn canceling_manual_alignment_restores_pose_and_clears_pointer_state() {
    use crate::app::align::drag::AlignDrag;
    use crate::app::app_test_support::{named_scene, test_app};
    use glam::{Affine3A, Vec3};
    use std::sync::Arc;

    let mut app = test_app("cancel-manual-align");
    let mut model = named_scene("moving", 0.0);
    let layer = model.meshes()[0].id();
    let before = Affine3A::from_translation(Vec3::X);
    model.meshes_mut()[0].transform = Affine3A::from_translation(Vec3::Y);
    app.workspace.scenes[0].document.scene = Some(Arc::new(model));
    let mut scene = app.active_context().expect("live scene");
    scene.tools.align.drag = Some(AlignDrag {
        layer,
        start: before,
        grab_local: Vec3::ZERO,
    });
    scene.tools.align.drag_last_pointer_pos = Some(egui::pos2(10.0, 20.0));
    scene.tools.align.drag_modifiers = Some(egui::Modifiers::CTRL);
    scene.tools.align.drag_pose_changed = true;
    scene.document.unsaved_drag_pose = true;

    scene.rollback_align_drag();

    assert_eq!(
        scene.document.scene.as_ref().expect("scene").meshes()[0].transform,
        before
    );
    assert!(scene.tools.align.drag.is_none());
    assert!(scene.tools.align.drag_last_pointer_pos.is_none());
    assert!(scene.tools.align.drag_modifiers.is_none());
    assert!(!scene.tools.align.drag_pose_changed);
    assert!(!scene.document.unsaved_drag_pose);
}

#[path = "gesture_tests.rs"]
mod gesture_tests;
