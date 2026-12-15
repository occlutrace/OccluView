//! Input ownership for the sculpt brush and align tool: hotkey routing,
//! pointer and overlay gates, and how modifiers shape a queued brush sample.
#![allow(clippy::expect_used, clippy::float_cmp)]

mod gesture_routing;

use std::collections::VecDeque;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use eframe::egui;
use glam::{Affine3A, Quat, Vec3};

use occluview_core::{Camera, Mesh, Scene, SceneMesh, Vertex};
use occluview_mesh_edit::mesh_edit_buffers_from_mesh;
use occluview_render::PreparedSceneTopology;

use crate::app::app_test_support::test_app;
use crate::app::workspace;
use crate::app::OccluViewApp;
use crate::i18n::message_id;
use crate::mesh_editor::overlay::{self, EditorTab};
use crate::sculpt::kernel::{BrushMode, BrushRayStep, BrushSession};
use crate::sculpt::tool::{SculptSession, SculptTip, SculptToolKind, StrokeState};
use crate::sculpt::worker::{SculptWorker, SculptWorkerInput};

fn triangle(x: f32) -> Mesh {
    Mesh::new(
        Some("quad".to_string()),
        vec![
            Vertex::at(Vec3::new(x, 0.0, 0.0)),
            Vertex::at(Vec3::new(x + 1.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(x, 1.0, 0.0)),
        ],
        vec![0, 1, 2],
    )
    .expect("a triangle is a mesh")
}

fn app_with_an_edit_session(name: &str) -> OccluViewApp {
    let mut app = test_app(name);
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(triangle(0.0)));
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("scene");
    let entry = &scene.meshes()[0];
    assert!(
        app.workspace.scenes[0]
            .document
            .edit_mode
            .begin_face_selection(entry, scene.as_ref()),
        "the fixture must open an edit session"
    );
    app.workspace.scenes[0].tools.editor_tab = EditorTab::EditMesh;
    app
}

fn key_event(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn press_key(app: &mut OccluViewApp, key: egui::Key, modifiers: egui::Modifiers) -> bool {
    let ctx = egui::Context::default();
    let mut consumed = false;
    let raw = egui::RawInput {
        events: vec![key_event(key, modifiers)],
        ..Default::default()
    };
    ctx.run_ui(raw, |ui| {
        consumed = app
            .active_context()
            .expect("live test scene")
            .handle_sculpt_hotkeys(ui.ctx());
    })
    .drop_without_applying_deltas();
    consumed
}

fn flat_sculpt_fixture() -> (OccluViewApp, Arc<Mesh>) {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for row in 0..17_u32 {
        for column in 0..17_u32 {
            let x = f32::from(u16::try_from(column).expect("small column")) * 0.25 - 2.0;
            let y = f32::from(u16::try_from(row).expect("small row")) * 0.25 - 2.0;
            vertices.push(Vertex::at(Vec3::new(x, y, 0.0)));
            if row < 16 && column < 16 {
                let corner = row * 17 + column;
                indices.extend_from_slice(&[
                    corner,
                    corner + 1,
                    corner + 18,
                    corner,
                    corner + 18,
                    corner + 17,
                ]);
            }
        }
    }
    let mesh = Mesh::new(Some("sheet".into()), vertices, indices).expect("grid mesh");
    mesh.warm_bvh();
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    let scene = Arc::new(scene);
    let entry = &scene.meshes()[0];
    let base = Arc::clone(&entry.mesh);
    let mut app = test_app("sculpt-overlay-gap-replay");
    assert!(app.workspace.scenes[0]
        .document
        .edit_mode
        .begin_face_selection(entry, &scene));
    app.workspace.scenes[0].document.scene = Some(Arc::clone(&scene));
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    app.workspace.scenes[0].render.camera = Some(sculpt_camera(8.0));
    app.workspace.scenes[0].tools.sculpt.worker = Some(spawn_sculpt_worker(entry));
    (app, base)
}

fn sculpt_camera(orthographic_height: f32) -> Camera {
    Camera {
        target: Vec3::ZERO,
        distance: 100.0,
        orientation: Some(Quat::IDENTITY),
        orthographic_height,
        near: 0.1,
        far: 200.0,
        ..Default::default()
    }
}

fn spawn_sculpt_worker(entry: &SceneMesh) -> SculptWorker {
    let mesh = Arc::clone(&entry.mesh);
    mesh.warm_bvh();
    let session = BrushSession::prepare(&mesh_edit_buffers_from_mesh(&mesh)).expect("prepare");
    SculptWorker::spawn(SculptSession {
        layer_id: entry.id(),
        topology_id: mesh.topology_id(),
        session,
        base_mesh: Arc::clone(&mesh),
        shadow: Arc::new(RwLock::new(mesh.vertices().to_vec())),
        topology: PreparedSceneTopology::from_mesh(&mesh),
        world_to_local: Affine3A::IDENTITY,
        local_per_world: 1.0,
        dirty_stroke: false,
        topology_dirty_stroke: false,
        stroke_start_mesh: None,
    })
}

fn drain_sculpt_worker(app: &mut OccluViewApp, ctx: &egui::Context, failure_message: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        app.active_context()
            .expect("live test scene")
            .poll_sculpt_worker(ctx);
        if app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .is_some_and(SculptWorker::is_quiescent)
        {
            app.active_context()
                .expect("live test scene")
                .poll_sculpt_worker(ctx);
            break;
        }
        let worker = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("sculpt worker");
        assert!(
            worker.wait_until_idle(deadline.saturating_duration_since(Instant::now())),
            "{failure_message}"
        );
    }
}

fn show_occluding_panel(ctx: &egui::Context) {
    egui::Area::new(egui::Id::new("occluding-test-panel"))
        .order(egui::Order::Middle)
        .fixed_pos(egui::pos2(780.0, 480.0))
        .show(ctx, |panel| {
            panel.allocate_exact_size(egui::vec2(40.0, 40.0), egui::Sense::click());
        });
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "Keep the complete gesture and its state assertions in one regression scenario."
)]
fn sculpt_reentry_after_an_overlay_leaves_the_hidden_surface_untouched() {
    let (mut app, base) = flat_sculpt_fixture();
    let ctx = egui::Context::default();
    overlay::set_sculpt_radius_mm(
        &ctx,
        workspace::id::SceneKey::INITIAL,
        SculptTip::Ball,
        0.5,
    );
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1000.0));
    let left = egui::pos2(700.0, 500.0);
    let hidden = egui::pos2(800.0, 500.0);
    let right = egui::pos2(900.0, 500.0);
    let button = |point, pressed| egui::Event::PointerButton {
        pos: point,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    // Panels need a sizing frame before they hit-test.
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            ..Default::default()
        },
        |ui| {
            ui.allocate_rect(viewport, egui::Sense::click_and_drag());
            show_occluding_panel(&ctx);
        },
    )
    .drop_without_applying_deltas();
    for events in [
        vec![egui::Event::PointerMoved(left), button(left, true)],
        vec![
            egui::Event::PointerMoved(hidden),
            egui::Event::PointerMoved(right),
        ],
        vec![button(right, false)],
    ] {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                events,
                ..Default::default()
            },
            |ui| {
                let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
                show_occluding_panel(&ctx);
                assert!(!app
                    .active_context()
                    .expect("live test scene")
                    .viewport_press_owned(&ctx, &response, hidden));
                let _ = app
                    .active_context()
                    .expect("live test scene")
                    .handle_sculpt_drag(&ctx, &response, false);
            },
        )
        .drop_without_applying_deltas();
        drain_sculpt_worker(&mut app, &ctx, "worker finishes the ray path");
    }
    assert!(app.workspace.scenes[0].tools.sculpt.stroke.is_none());
    let committed = Arc::clone(
        &app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("scene")
            .meshes()[0]
            .mesh,
    );
    assert!(committed
        .vertices()
        .iter()
        .any(|vertex| vertex.position[2] > 1.0e-4));
    let middle: Vec<_> = committed
        .vertices()
        .iter()
        .filter(|vertex| vertex.position[0].abs() < 0.1 && vertex.position[1].abs() < 0.1)
        .collect();
    assert!(!middle.is_empty(), "the hidden centre remains in the mesh");
    assert!(
        middle
            .iter()
            .all(|vertex| vertex.position[2].abs() < 1.0e-6),
        "re-entry starts a new path instead of carving across the panel"
    );
    app.active_context()
        .expect("live test scene")
        .apply_history_navigation_now(false, &ctx);
    let undone = &app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("undo scene")
        .meshes()[0]
        .mesh;
    assert_eq!(undone.vertices(), base.vertices());
    assert_eq!(undone.indices(), base.indices());
    app.active_context()
        .expect("live test scene")
        .apply_history_navigation_now(true, &ctx);
    let redone = &app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("redo scene")
        .meshes()[0]
        .mesh;
    assert_eq!(redone.vertices(), committed.vertices());
    assert_eq!(redone.indices(), committed.indices());
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "The event batch and resulting worker samples are asserted in one scenario."
)]
fn active_move_uses_its_modifier_state_even_when_release_clears_shift_same_frame() {
    let mut app = app_with_an_edit_session("sculpt-active-modifier-order");
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::Smooth);
    app.workspace.scenes[0].render.camera = Some(sculpt_camera(2.0));
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("scene");
    let entry = &scene.meshes()[0];
    let layer_id = entry.id();
    app.workspace.scenes[0].tools.sculpt.worker = Some(spawn_sculpt_worker(entry));
    drop(scene);

    let ctx = egui::Context::default();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let start = egui::pos2(200.0, 200.0);
    let moved = egui::pos2(210.0, 190.0);
    let shift = egui::Modifiers {
        shift: true,
        ..Default::default()
    };
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        },
        |ui| {
            ui.allocate_rect(viewport, egui::Sense::click_and_drag());
        },
    )
    .drop_without_applying_deltas();
    app.workspace.scenes[0].tools.sculpt.stroke = Some(StrokeState {
        layer_id,
        last_pointer: [start.x, start.y],
        input_pointer: [start.x, start.y],
        last_ray: None,
        hold_seconds: 0.0,
        path_break_pending: false,
        release_pending: false,
        retained_samples: VecDeque::new(),
    });
    app.workspace.scenes[0].document.unsaved_sculpt_stroke = true;

    let mut sampled_strength = None;
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![
                egui::Event::ModifiersChanged(shift),
                egui::Event::PointerMoved(moved),
                egui::Event::ModifiersChanged(egui::Modifiers::NONE),
            ],
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
            assert!(app
                .active_context()
                .expect("live test scene")
                .handle_sculpt_drag(ui.ctx(), &response, false));
            sampled_strength = app.workspace.scenes[0]
                .tools
                .sculpt
                .stroke
                .as_ref()
                .and_then(|stroke| stroke.last_ray.as_ref())
                .map(|step| step.strength);
        },
    )
    .drop_without_applying_deltas();

    assert_eq!(
        sampled_strength,
        Some(SculptToolKind::Smooth.default_strength() * 2.0),
        "the accepted worker ray uses Shift from the move, even though the frame ends unshifted"
    );

    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![egui::Event::PointerButton {
                pos: moved,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
            let _ = app
                .active_context()
                .expect("live test scene")
                .handle_sculpt_drag(ui.ctx(), &response, false);
        },
    )
    .drop_without_applying_deltas();
    assert!(app.workspace.scenes[0].tools.sculpt.stroke.is_none());

    drain_sculpt_worker(&mut app, &ctx, "the worker did not finish the ray");
    assert!(app.ui.app_error.is_none(), "the worker accepted the ray");
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "One saturated worker scenario covers captured modes, a panel gap, release and ordered Finish."
)]
fn saturated_active_input_retains_modifier_samples_across_a_path_break_before_finish() {
    let mut app = app_with_an_edit_session("sculpt-retained-modifier-boundary");
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    app.workspace.scenes[0].render.camera = Some(sculpt_camera(2.0));
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("scene");
    let entry = &scene.meshes()[0];
    let layer_id = entry.id();
    let worker = spawn_sculpt_worker(entry);
    worker.set_queue_paused_for_tests(true);
    let make_step = |mode, x| BrushRayStep {
        origin: [x, 0.25, 10.0],
        direction: [0.0, 0.0, -1.0],
        near_mm: 0.0,
        far_mm: 20.0,
        clip_plane: None,
        radius_mm: 0.75,
        strength: 0.35,
        mode,
        tip: SculptTip::Ball,
        axis: None,
        hold: false,
        preserve_skirt: false,
    };
    let queued = [
        make_step(BrushMode::Add, 0.2),
        make_step(BrushMode::Smooth, 0.3),
        make_step(BrushMode::Relax, 0.4),
        make_step(BrushMode::Remove, 0.5),
    ];
    for step in &queued {
        assert!(worker.try_apply_ray_step(step.clone()));
    }
    app.workspace.scenes[0].tools.sculpt.worker = Some(worker);
    app.workspace.scenes[0].tools.sculpt.stroke = Some(StrokeState {
        layer_id,
        last_pointer: [200.0, 200.0],
        input_pointer: [200.0, 200.0],
        last_ray: Some(queued[0].clone()),
        hold_seconds: 0.0,
        path_break_pending: false,
        release_pending: false,
        retained_samples: VecDeque::new(),
    });
    app.workspace.scenes[0].document.unsaved_sculpt_stroke = true;
    drop(scene);

    let ctx = egui::Context::default();
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let start = egui::pos2(200.0, 200.0);
    let remove_point = egui::pos2(208.0, 192.0);
    let outside = egui::pos2(450.0, 220.0);
    let add_point = egui::pos2(220.0, 180.0);
    let final_point = egui::pos2(228.0, 174.0);
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![
                egui::Event::PointerMoved(start),
                egui::Event::PointerButton {
                    pos: start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        },
        |ui| {
            ui.allocate_rect(viewport, egui::Sense::click_and_drag());
        },
    )
    .drop_without_applying_deltas();

    let shift = egui::Modifiers {
        shift: true,
        ..Default::default()
    };
    let control = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(viewport),
            events: vec![
                egui::Event::ModifiersChanged(shift),
                egui::Event::PointerMoved(remove_point),
                egui::Event::PointerMoved(outside),
                egui::Event::ModifiersChanged(control),
                egui::Event::PointerMoved(add_point),
                egui::Event::ModifiersChanged(egui::Modifiers::NONE),
                egui::Event::PointerMoved(final_point),
                egui::Event::PointerButton {
                    pos: final_point,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        },
        |ui| {
            let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
            assert!(app
                .active_context()
                .expect("live test scene")
                .handle_sculpt_drag(ui.ctx(), &response, false));
        },
    )
    .drop_without_applying_deltas();

    let stroke = app.workspace.scenes[0]
        .tools
        .sculpt
        .stroke
        .as_ref()
        .expect("release waits for drain");
    assert!(app.workspace.scenes[0].tools.sculpt.finish_retry);
    assert_eq!(stroke.retained_samples.len(), 3);
    assert_eq!(stroke.retained_samples[0].step.mode, BrushMode::Remove);
    assert!(!stroke.retained_samples[0].break_before);
    assert_eq!(stroke.retained_samples[1].step.mode, BrushMode::Add);
    assert!(stroke.retained_samples[1].step.preserve_skirt);
    assert!(stroke.retained_samples[1].break_before);
    assert_eq!(stroke.retained_samples[2].step.mode, BrushMode::Add);
    assert!(!stroke.retained_samples[2].step.preserve_skirt);
    assert!(!stroke.retained_samples[2].break_before);
    assert_eq!(
        stroke.retained_samples[0].pointer,
        [remove_point.x, remove_point.y]
    );
    assert_eq!(
        stroke.retained_samples[1].pointer,
        [add_point.x, add_point.y]
    );
    assert_eq!(
        stroke.retained_samples[2].pointer,
        [final_point.x, final_point.y]
    );

    app.workspace.scenes[0]
        .tools
        .sculpt
        .worker
        .as_ref()
        .expect("worker")
        .set_queue_paused_for_tests(false);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        app.active_context()
            .expect("live test scene")
            .poll_sculpt_worker(&ctx);
        let finished = app.workspace.scenes[0].tools.sculpt.stroke.is_none()
            && app.workspace.scenes[0]
                .tools
                .sculpt
                .worker
                .as_ref()
                .is_some_and(SculptWorker::is_quiescent);
        if finished {
            app.active_context()
                .expect("live test scene")
                .poll_sculpt_worker(&ctx);
            break;
        }
        let worker = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        assert!(
            worker.wait_until_idle(deadline.saturating_duration_since(Instant::now())),
            "retained samples did not finish"
        );
    }

    let trace = app.workspace.scenes[0]
        .tools
        .sculpt
        .worker
        .as_ref()
        .expect("worker")
        .take_input_trace_for_tests();
    let suffix: Vec<_> = trace.iter().rev().take(5).copied().collect();
    let suffix = suffix.into_iter().rev().collect::<Vec<_>>();
    assert!(
        matches!(
            suffix.as_slice(),
            [
                SculptWorkerInput::Ray {
                    mode: BrushMode::Remove,
                    preserve_skirt: false,
                    ..
                },
                SculptWorkerInput::BreakPath,
                SculptWorkerInput::Ray {
                    mode: BrushMode::Add,
                    preserve_skirt: true,
                    ..
                },
                SculptWorkerInput::Ray {
                    mode: BrushMode::Add,
                    preserve_skirt: false,
                    ..
                },
                SculptWorkerInput::Finish,
            ]
        ),
        "captured modifiers and the path boundary reach the worker in order: {suffix:?}"
    );
    assert!(app.ui.app_error.is_none());
}

#[test]
fn sculpt_press_keeps_its_ray_while_the_surface_session_prepares() {
    let mut app = app_with_an_edit_session("sculpt-cursor-readiness");
    app.workspace.scenes[0].tools.sculpt.armed = Some(SculptToolKind::AddRemove);
    app.workspace.scenes[0].render.camera = Some(sculpt_camera(2.0));
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("scene");
    assert!(
        !scene.meshes()[0].mesh.bvh_is_ready(),
        "the fixture must start cold, or there is nothing to prove"
    );
    assert!(
        app.workspace.scenes[0].tools.sculpt.worker.is_none(),
        "and no prepared worker may exist yet"
    );

    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1000.0));
    let press_point = egui::pos2(900.0, 400.0);
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            events: vec![egui::Event::PointerMoved(press_point)],
            ..Default::default()
        },
        |ui| {
            ui.allocate_rect(screen, egui::Sense::click_and_drag());
        },
    )
    .drop_without_applying_deltas();

    let press = egui::RawInput {
        screen_rect: Some(screen),
        events: vec![egui::Event::PointerButton {
            pos: press_point,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
        ..Default::default()
    };
    ctx.run_ui(press, |ui| {
        let response = ui.allocate_rect(screen, egui::Sense::click_and_drag());
        assert!(
            response.contains_pointer(),
            "the pointer is inside the viewport"
        );
        assert!(
            app.active_context()
                .expect("live test scene")
                .viewport_press_owned(ui.ctx(), &response, press_point),
            "the preparation fixture must press the scene outside overlay controls"
        );
        let _ = app
            .active_context()
            .expect("live test scene")
            .handle_sculpt_drag(ui.ctx(), &response, false);
    })
    .drop_without_applying_deltas();

    assert!(
        app.workspace.scenes[0].tools.sculpt.stroke.is_none(),
        "a cold surface must not start a stroke it cannot sample"
    );
    assert_eq!(
        app.workspace.scenes[0].tools.sculpt.pending_presses.len(),
        1,
        "the valid pointer ray stays queued while the surface session prepares"
    );
    assert_eq!(
        app.workspace.scenes[0].presentation.status_message,
        Some(
            app.ui
                .locale
                .tr(message_id!("sculpt-preparing"))
        ),
        "the operator is told the brush is still preparing rather than getting a dead press"
    );
}
