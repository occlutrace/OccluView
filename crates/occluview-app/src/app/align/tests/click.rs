//! Click and pair assembly for the align tool, exercised through egui.
//!
//! A clicked point and its normal stay in the layer's local frame; the fixed half
//! reaches the fit in world coordinates, its normal as the inverse transpose.

use std::sync::Arc;

use eframe::egui;
use glam::{Affine3A, DQuat, DVec3, Quat, Vec3};
use occluview_align::Rigid;
use occluview_core::{Camera, Mesh, Scene, SceneMesh, Vertex};

use crate::align::tool::AlignPoint;
use crate::app::test_support::{named_scene, push_named_layer, test_app};
use crate::contact::state::ContactPair;
use crate::viewer::pick_scene_hit;

fn press(pos: egui::Pos2) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }
}

fn release(pos: egui::Pos2) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    }
}

#[test]
fn placing_a_landmark_discards_the_fit_with_previous_points() {
    use crate::align::worker::AlignOutcome;

    let mut app = test_app("align-click-obsolete-fit");
    let mut scene = named_scene("moving", 0.0);
    let moving = scene.meshes()[0].id();
    let fixed = push_named_layer(&mut scene, "fixed", 5.0);
    let camera = crate::viewer::home_camera_for_scene(&scene);
    app.workspace.scenes[0].document.scene = Some(scene.into());
    app.workspace.scenes[0].render.camera = Some(camera);
    let ctx = app.ui.repaint_ctx.clone();
    let mut scene = app.active_context().expect("live scene");
    scene.tools.align.tool.arm();
    for local in [Vec3::ZERO, Vec3::Y] {
        for layer in [moving, fixed] {
            scene.tools.align.tool.click(AlignPoint {
                layer,
                local,
                normal: Vec3::Z,
            });
        }
    }
    assert!(scene.tools.align.tool.can_align());
    let generation = scene.align_worker_mut().generation();
    scene.tools.align.pending_fit = scene.current_fit_key();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let (pointer, _) =
        crate::viewer::project_world_to_viewport(&camera, screen, Vec3::new(0.25, 0.25, 0.0))
            .expect("surface projects into viewport");
    for events in [
        vec![egui::Event::PointerMoved(pointer)],
        vec![press(pointer)],
        vec![release(pointer)],
    ] {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| {
                let response = ui.interact(
                    screen,
                    egui::Id::new("landmark-viewport"),
                    egui::Sense::click(),
                );
                scene.handle_align_click(&response, ui.ctx());
            },
        )
        .drop_without_applying_deltas();
    }
    assert!(
        scene.tools.align.tool.pending().is_some(),
        "the click must place a landmark"
    );
    scene.align_worker_mut().publish_for_tests(
        generation,
        AlignOutcome::Aligned {
            correction: Rigid::new(DQuat::IDENTITY, DVec3::X),
            rejected: Vec::new(),
        },
    );
    scene.drain_align_worker(&ctx);
    assert_eq!(
        scene.document.scene.as_ref().expect("scene").meshes()[0].transform,
        Affine3A::IDENTITY
    );
    assert_eq!(scene.document.edit_mode.undo_len(), 0);
}

fn assert_same_direction(actual: Vec3, expected: Vec3, what: &str) {
    let delta = actual.normalize_or_zero() - expected.normalize_or_zero();
    assert!(delta.length() < 1.0e-5, "{what}: got {actual:?}");
}

/// Geometric normal of triangle 0, which the click path must reproduce.
fn local_triangle_normal(entry: &SceneMesh) -> Vec3 {
    let indices = entry.mesh.indices();
    let vertices = entry.mesh.vertices();
    let corner = |slot: usize| Vec3::from_array(vertices[indices[slot] as usize].position);
    (corner(1) - corner(0))
        .cross(corner(2) - corner(0))
        .normalize()
}

#[test]
fn fixed_pair_normals_use_the_inverse_transpose_for_scaled_instances() {
    let mut app = test_app("align-fixed-normal-frame");
    let mut scene = Scene::new();
    let moving_id = push_named_layer(&mut scene, "moving", 0.0);
    let fixed_id = push_named_layer(&mut scene, "fixed", 5.0);
    scene.meshes_mut()[1].transform = Affine3A::from_scale(Vec3::new(2.0, 1.0, 1.0));
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));

    app.workspace.scenes[0].tools.align.tool.arm();
    app.workspace.scenes[0]
        .tools
        .align
        .tool
        .imply_pair(&[moving_id, fixed_id]);
    app.workspace.scenes[0].tools.align.tool.click(AlignPoint {
        layer: moving_id,
        local: Vec3::new(1.0, 0.0, 0.0),
        normal: Vec3::Y,
    });
    app.workspace.scenes[0].tools.align.tool.click(AlignPoint {
        layer: fixed_id,
        local: Vec3::new(1.0, 1.0, 0.0),
        normal: Vec3::new(1.0, 1.0, 0.0),
    });

    let pairs = app
        .active_context()
        .expect("live test scene")
        .align_world_pairs();
    assert_eq!(pairs.len(), 1, "two clicks make one pair");
    let fixed_normal = pairs[0].fixed_normal.as_vec3();

    let inverse_transpose = Vec3::new(0.5, 1.0, 0.0).normalize();
    let direct_vector_transform = Vec3::new(2.0, 1.0, 0.0).normalize();
    assert_same_direction(
        fixed_normal,
        inverse_transpose,
        "the fixed normal reaches the fit as the inverse transpose of its instance",
    );
    assert!(
        (fixed_normal - direct_vector_transform).length() > 0.1,
        "a direct vector transform must not pass: got {fixed_normal:?}"
    );
    assert_same_direction(
        pairs[0].moving_normal.as_vec3(),
        Vec3::Y,
        "the moving half stays in its layer's local frame",
    );
}

#[test]
fn clicked_triangle_normals_stay_in_the_mesh_local_frame() {
    let mut app = test_app("align-click-normal-frame");
    let mesh = Mesh::new(
        Some("surface".to_string()),
        vec![
            Vertex::at(Vec3::new(-10.0, -10.0, 0.0)),
            Vertex::at(Vec3::new(10.0, -10.0, 0.0)),
            Vertex::at(Vec3::new(0.0, 10.0, 0.0)),
        ],
        vec![0, 1, 2],
    )
    .expect("test mesh");
    // Half a turn about x: local +Z reaches the world as -Z.
    let transform = Affine3A::from_rotation_x(std::f32::consts::PI);
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh).with_transform(transform));
    let layer_id = scene.meshes()[0].id();
    let scene = Arc::new(scene);
    app.workspace.scenes[0].document.scene = Some(Arc::clone(&scene));
    app.workspace.scenes[0].render.camera =
        Some(crate::viewer::home_camera_for_scene(scene.as_ref()));
    app.workspace.scenes[0].tools.align.tool.arm();

    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let (consumed, rect, pointer) = click_triangle_viewport_sequence(&mut app, &ctx, screen);
    assert!(consumed, "the armed tool consumes the click");

    let pending = app.workspace.scenes[0]
        .tools
        .align
        .tool
        .pending()
        .expect("the first click places a point");
    assert_eq!(
        pending.layer, layer_id,
        "the point belongs to the clicked layer"
    );

    let local_normal = local_triangle_normal(&scene.meshes()[0]);
    assert_same_direction(
        pending.normal,
        local_normal,
        "the stored normal is the local one",
    );
    let world_normal = transform
        .transform_vector3(local_normal)
        .normalize_or_zero();
    assert!(
        pending.normal.dot(world_normal) < 0.9,
        "the stored normal must not be the world-frame one: {:?} vs {:?}",
        pending.normal,
        world_normal
    );

    let hit = pick_scene_hit(
        app.workspace.scenes[0]
            .render
            .camera
            .as_ref()
            .expect("camera"),
        rect,
        pointer,
        scene.as_ref(),
    )
    .expect("the same ray hits the surface");
    let expected_local = transform.inverse().transform_point3(hit.point);
    assert!(
        (pending.local - expected_local).length() < 1.0e-3,
        "the stored point is the hit in the layer's frame: {:?} vs {:?}",
        pending.local,
        expected_local
    );
}

fn click_triangle_viewport_sequence(
    app: &mut crate::app::OccluViewApp,
    ctx: &egui::Context,
    screen: egui::Rect,
) -> (bool, egui::Rect, egui::Pos2) {
    let pointer = screen.center();
    let mut clicked = None;
    for events in [
        vec![egui::Event::PointerMoved(pointer)],
        vec![egui::Event::PointerMoved(pointer), press(pointer)],
        vec![egui::Event::PointerMoved(pointer), release(pointer)],
    ] {
        let raw = egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        ctx.run_ui(raw, |ui| {
            let ctx = ui.ctx().clone();
            let response = ui.allocate_response(ui.available_size(), egui::Sense::click());
            if response.clicked_by(egui::PointerButton::Primary) {
                let consumed = app
                    .active_context()
                    .expect("live test scene")
                    .handle_align_click(&response, &ctx);
                clicked = Some((
                    consumed,
                    response.rect,
                    response
                        .interact_pointer_pos()
                        .expect("a click has a position"),
                ));
            }
        })
        .drop_without_applying_deltas();
    }
    clicked.expect("the release frame is a click on the viewport")
}

#[test]
fn a_click_over_the_contact_strip_does_not_place_a_landmark() {
    let mut app = test_app("align-click-contact-strip");
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::new(-1000.0, -1000.0, 0.0)),
            Vertex::at(Vec3::new(1000.0, -1000.0, 0.0)),
            Vertex::at(Vec3::new(1000.0, 1000.0, 0.0)),
            Vertex::at(Vec3::new(-1000.0, 1000.0, 0.0)),
        ],
        vec![0, 1, 2, 0, 2, 3],
    )
    .expect("a large square mesh");
    let mut scene = Scene::new();
    let moving = scene.add(SceneMesh::new(mesh.clone()));
    let fixed = scene.add(SceneMesh::new(mesh));
    let moving = scene.meshes()[moving].id();
    let fixed = scene.meshes()[fixed].id();
    let camera = Camera {
        target: Vec3::ZERO,
        orientation: Some(Quat::IDENTITY),
        distance: 100.0,
        orthographic_height: 100.0,
        near: 0.0,
        far: 1000.0,
        ..Camera::default()
    };
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    app.workspace.scenes[0].render.camera = Some(camera);

    let ctx = app.ui.repaint_ctx.clone();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let mut context = app.active_context().expect("live test scene");
    context.tools.align.tool.arm();
    context.tools.align.tool.imply_pair(&[moving, fixed]);
    context.tools.contacts.open(ContactPair {
        subject: moving,
        antagonist: fixed,
    });
    let pointer = context.scene_contact_bar_rect(&ctx, screen).center();

    for events in [
        vec![egui::Event::PointerMoved(pointer)],
        vec![press(pointer)],
        vec![release(pointer)],
    ] {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| {
                let response = ui.interact(
                    screen,
                    egui::Id::new("contact-strip-align-click-viewport"),
                    egui::Sense::click(),
                );
                context.handle_align_click(&response, ui.ctx());
            },
        )
        .drop_without_applying_deltas();
    }
    assert!(
        context.tools.align.tool.pending().is_none(),
        "a click on the contact strip must not place a landmark behind it"
    );
}

/// An accepted fit must wake an idle egui loop; the panel captures `busy` before dispatch.
#[test]
fn accepted_point_fit_requests_a_repaint_for_the_idle_loop() {
    let mut app = test_app("align-accepted-job-repaints");
    let ctx = app.ui.repaint_ctx.clone();
    let (sender, receiver) = std::sync::mpsc::channel();
    // egui calls the callback only when the new repaint is sooner than the one already scheduled.
    ctx.set_request_repaint_callback(move |_| {
        let _ignored = sender.send(());
    });

    let mut scene = named_scene("lower", 0.0);
    let lower_id = scene.meshes()[0].id();
    let upper_id = push_named_layer(&mut scene, "upper", 5.0);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    // Set up the model directly: arming also repaints.
    app.workspace.scenes[0].tools.align.tool.arm();
    app.workspace.scenes[0]
        .tools
        .align
        .tool
        .imply_pair(&[lower_id, upper_id]);

    let moving_id = app.workspace.scenes[0]
        .tools
        .align
        .tool
        .moving_layer()
        .expect("moving scan");
    let fixed_id = app.workspace.scenes[0]
        .tools
        .align
        .tool
        .fixed_layer()
        .expect("fixed scan");
    for offset in [0.1, 0.3] {
        app.workspace.scenes[0].tools.align.tool.click(AlignPoint {
            layer: moving_id,
            local: Vec3::new(offset, 0.2, 0.0),
            normal: Vec3::Z,
        });
        app.workspace.scenes[0].tools.align.tool.click(AlignPoint {
            layer: fixed_id,
            local: Vec3::new(5.1 + offset, 0.2, 0.0),
            normal: Vec3::Z,
        });
    }
    assert!(app.workspace.scenes[0].tools.align.tool.can_align());
    app.active_context()
        .expect("live test scene")
        .run_align_fit();

    assert!(
        ctx.has_requested_repaint(),
        "an accepted fit leaves an immediate repaint scheduled"
    );
    assert!(
        app.workspace.scenes[0]
            .tools
            .align
            .worker
            .as_ref()
            .is_some_and(|worker| worker.is_busy() || worker.has_pending_output()),
        "the fit must cross the worker submission boundary"
    );
    assert!(
        receiver
            .recv_timeout(std::time::Duration::from_secs(1))
            .is_ok(),
        "accepting a background fit must schedule a frame without pointer input"
    );
}

/// A stationary right-click is still a click when the pointer reached the click point
/// in the same frame as the press; arrival motion must not suppress the undo.
#[test]
fn stationary_right_click_undoes_the_last_arrow_after_pointer_motion() {
    let mut app = test_app("align-undo-after-pointer-move");
    let mut scene = named_scene("moving", 0.0);
    let moving = scene.meshes()[0].id();
    let fixed = push_named_layer(&mut scene, "fixed", 5.0);
    app.workspace.scenes[0].document.scene = Some(scene.into());
    let ctx = app.ui.repaint_ctx.clone();
    {
        let mut context = app.active_context().expect("live test scene");
        context.tools.align.tool.arm();
        context.tools.align.tool.imply_pair(&[moving, fixed]);
        context.tools.align.tool.click(AlignPoint {
            layer: moving,
            local: Vec3::ZERO,
            normal: Vec3::Z,
        });
        context.tools.align.tool.click(AlignPoint {
            layer: fixed,
            local: Vec3::ZERO,
            normal: Vec3::Z,
        });
        assert_eq!(
            context.tools.align.tool.pairs().len(),
            1,
            "fixture: one arrow is placed before the right-click"
        );
    }

    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let earlier = egui::pos2(120.0, 120.0);
    let clicked_at = egui::pos2(140.0, 140.0);
    let viewport = egui::Id::new("align-undo-viewport");
    let secondary = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Secondary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let mut consumed_on_click = None;
    for events in [
        vec![egui::Event::PointerMoved(earlier)],
        vec![
            egui::Event::MouseMoved(egui::vec2(20.0, 20.0)),
            egui::Event::PointerMoved(clicked_at),
            secondary(clicked_at, true),
        ],
        vec![secondary(clicked_at, false)],
    ] {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                focused: true,
                ..Default::default()
            },
            |ui| {
                let response = ui.interact(screen, viewport, egui::Sense::click());
                let frame_ctx = ui.ctx().clone();
                let mut context = app.active_context().expect("live test scene");
                let consumed = context.handle_align_undo_click(&response, &frame_ctx);
                if response.secondary_clicked() {
                    consumed_on_click = Some(consumed);
                }
            },
        )
        .drop_without_applying_deltas();
    }
    assert!(
        consumed_on_click.is_some(),
        "fixture: pressing and releasing at one point is a secondary click"
    );
    assert_eq!(
        consumed_on_click,
        Some(true),
        "a stationary right-click must consume the click and undo the last arrow"
    );
    assert!(
        app.workspace.scenes[0].tools.align.tool.pairs().is_empty(),
        "the last arrow must be removed by a stationary right-click"
    );
}
