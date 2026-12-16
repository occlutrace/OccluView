//! Align drag core tests: constraints, projected pointers, and drag state transitions.

use std::sync::Arc;

use eframe::egui;
use glam::{Affine3A, Quat, Vec3};
use occluview_core::{Camera, Scene, SceneMeshId};

use crate::align::drag::DragConstraint;
use crate::align::state::AlignDrag;
use crate::app::OccluViewApp;
use crate::app::app_test_support::{named_scene, test_app};
use crate::viewer::project_world_to_viewport;

use super::*;

fn rig(name: &str) -> (OccluViewApp, SceneMeshId, Camera) {
    let mut app = test_app(name);
    app.workspace.scenes[0].document.scene = Some(Arc::new(named_scene("jaw", 0.0)));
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

#[test]
fn a_ctrl_drag_step_turns_the_scan_about_its_centre_for_every_constraint() {
    let mut steps = Vec::new();
    for constraint in [
        DragConstraint::Free,
        DragConstraint::ZOnly,
        DragConstraint::XyPlane,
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
        app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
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
        let centre_world = entry.transform.transform_point3(entry.mesh.bbox().center());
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
        .bbox();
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
        project_world_to_viewport(&camera, viewport, point)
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
    let centre = scene.meshes()[0].mesh.bbox().center();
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
    app.workspace.scenes[0].document.scene = Some(Arc::new(Scene::new()));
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

struct MixedGestureFixture {
    app: OccluViewApp,
    id: SceneMeshId,
    camera: Camera,
    drag: AlignDrag,
    centre_local: Vec3,
}

fn mixed_gesture_fixture() -> MixedGestureFixture {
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
        .bbox()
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
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    MixedGestureFixture {
        app,
        id,
        camera,
        drag,
        centre_local,
    }
}

fn layer_transform(app: &OccluViewApp, id: SceneMeshId) -> Affine3A {
    app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("scene")
        .meshes()
        .iter()
        .find(|entry| entry.id() == id)
        .expect("layer")
        .transform
}

fn apply_mixed_drag_step(
    fixture: &mut MixedGestureFixture,
    motion: egui::Vec2,
    turning: bool,
    purpose: &str,
) -> (Affine3A, Affine3A) {
    let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
    let change = fixture
        .app
        .active_context()
        .expect("live test scene")
        .align_drag_step(
            fixture.drag,
            &fixture.camera,
            DragFrame {
                viewport,
                motion,
                turning,
            },
        )
        .expect(purpose);
    fixture
        .app
        .active_context()
        .expect("live test scene")
        .nudge_align_layer(fixture.id, change);
    (change, layer_transform(&fixture.app, fixture.id))
}

#[test]
fn changing_between_translation_and_tilt_turns_about_the_carried_centre() {
    let mut fixture = mixed_gesture_fixture();
    let centre_before = fixture.drag.start.transform_point3(fixture.centre_local);
    let (translation, translated) = apply_mixed_drag_step(
        &mut fixture,
        egui::vec2(12.0, -6.0),
        false,
        "plain movement step",
    );
    let translated_centre = translated.transform_point3(fixture.centre_local);
    assert!(
        (translated_centre - centre_before - Vec3::from(translation.translation)).length() < 1e-3,
        "plain movement should carry the centre with the layer"
    );

    let (rotation, turned) = apply_mixed_drag_step(
        &mut fixture,
        egui::vec2(40.0, 0.0),
        true,
        "Ctrl movement step",
    );
    assert!(
        (rotation.transform_point3(translated_centre) - translated_centre).length() < 1e-3,
        "adding Ctrl should turn about the centre in its current pose"
    );
    let turned_centre = turned.transform_point3(fixture.centre_local);
    assert!((turned_centre - translated_centre).length() < 1e-3);

    let (next_translation, moved_pose) = apply_mixed_drag_step(
        &mut fixture,
        egui::vec2(-5.0, 7.0),
        false,
        "plain movement after Ctrl",
    );
    let moved_centre = moved_pose.transform_point3(fixture.centre_local);
    assert!(
        (moved_centre - turned_centre - Vec3::from(next_translation.translation)).length() < 1e-3,
        "plain movement after Ctrl should carry the same centre"
    );

    let (final_rotation, _) = apply_mixed_drag_step(
        &mut fixture,
        egui::vec2(40.0, 0.0),
        true,
        "second Ctrl movement",
    );
    assert!(
        (final_rotation.transform_point3(moved_centre) - moved_centre).length() < 1e-3,
        "a later Ctrl step should turn about the carried centre"
    );
}

mod gesture;
mod history;
