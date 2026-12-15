//! Fixtures shared by the sculpt app tests.
#![allow(clippy::expect_used)]

use std::collections::VecDeque;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use eframe::egui;
use glam::Affine3A;
use occluview_core::test_support::coarse_ridge_mesh;
use occluview_core::{Mesh, Scene, SceneMesh, SceneMeshId};
use occluview_mesh_edit::mesh_edit_buffers_from_mesh;
use occluview_render::PreparedSceneTopology;

use crate::app::app_test_support::test_app;
use crate::app::OccluViewApp;
use crate::sculpt::kernel::{BrushSession, BrushStroke};
use crate::sculpt::tool::{SculptSession, StrokeState};
use crate::sculpt::worker::SculptWorker;

/// A spawned sculpt worker over `mesh`, ready for a session on `layer_id`.
pub(super) fn worker_for(mesh: &Mesh, layer_id: SceneMeshId) -> SculptWorker {
    mesh.warm_bvh();
    let brush = BrushSession::prepare(&mesh_edit_buffers_from_mesh(mesh)).expect("prepare");
    SculptWorker::spawn(SculptSession {
        layer_id,
        topology_id: mesh.topology_id(),
        session: brush,
        base_mesh: Arc::new(mesh.clone()),
        shadow: Arc::new(RwLock::new(mesh.vertices().to_vec())),
        topology: PreparedSceneTopology::from_mesh(mesh),
        world_to_local: Affine3A::IDENTITY,
        local_per_world: 1.0,
        dirty_stroke: false,
        topology_dirty_stroke: false,
        stroke_start_mesh: None,
    })
}

/// A 3.5 mm radius dab at the ridge top that densifies the mesh.
pub(super) fn densifying_stroke() -> BrushStroke {
    BrushStroke {
        center: [0.0, 0.0, 4.0],
        radius_mm: 3.5,
        strength: 1.0,
        view_dir: [0.0, 0.0, -1.0],
    }
}

/// The committed mesh of `layer_id` in the first scene.
pub(super) fn layer_mesh(app: &OccluViewApp, layer_id: SceneMeshId) -> Arc<Mesh> {
    app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("a scene")
        .meshes()
        .iter()
        .find(|entry| entry.id() == layer_id)
        .expect("the layer")
        .mesh
        .clone()
}

/// Wait for the worker thread to become idle before `deadline`; `true` when idle.
pub(super) fn wait_for_worker_idle(worker: &SculptWorker, deadline: Instant) -> bool {
    worker.wait_until_idle(deadline.saturating_duration_since(Instant::now()))
}

/// Length of the worker's live display shadow.
pub(super) fn sculpt_shadow_len(app: &OccluViewApp) -> usize {
    app.workspace.scenes[0]
        .tools
        .sculpt
        .worker
        .as_ref()
        .and_then(|worker| {
            worker
                .shadow()
                .try_read()
                .ok()
                .map(|vertices| vertices.len())
        })
        .unwrap_or(0)
}

/// An app with one coarse ridge layer, a worker and an open unsaved stroke.
pub(super) fn app_with_a_live_stroke(name: &str) -> (OccluViewApp, SceneMeshId) {
    let mut app = test_app(name);
    let mesh = coarse_ridge_mesh().expect("ridge mesh");
    let mut scene = Scene::new();
    let index = scene.add(SceneMesh::new(mesh));
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("scene");
    let entry = &scene.meshes()[index];
    let layer_id = entry.id();
    assert!(app.workspace.scenes[0]
        .document
        .edit_mode
        .begin_face_selection(entry, scene.as_ref()));
    let base = Arc::clone(&entry.mesh);
    drop(scene);

    app.workspace.scenes[0].tools.sculpt.worker = Some(worker_for(&base, layer_id));
    app.workspace.scenes[0].tools.sculpt.stroke = Some(StrokeState {
        layer_id,
        last_pointer: [0.0, 0.0],
        input_pointer: [0.0, 0.0],
        last_ray: None,
        hold_seconds: 0.0,
        path_break_pending: false,
        release_pending: false,
        retained_samples: VecDeque::new(),
    });
    app.workspace.scenes[0].document.unsaved_sculpt_stroke = true;
    (app, layer_id)
}

/// Poll the worker until the app owes a live stroke nothing more.
pub(super) fn pump_sculpt_worker_until_idle(app: &mut OccluViewApp) {
    let ctx = app.ui.repaint_ctx.clone();
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        app.active_context()
            .expect("live test scene")
            .poll_sculpt_worker(&ctx);
        app.active_context()
            .expect("live test scene")
            .settle_sculpt_work_marker();
        if !app
            .active_context()
            .expect("live test scene")
            .sculpt_has_live_work()
        {
            return;
        }
        assert!(Instant::now() < deadline, "the sculpt work never settled");
        let worker = app.workspace.scenes[0]
            .tools
            .sculpt
            .worker
            .as_ref()
            .expect("worker");
        assert!(
            wait_for_worker_idle(worker, deadline),
            "the sculpt work never settled"
        );
    }
}

/// Run one ctrl wheel frame of `delta_y` points and report whether the brush claims it.
pub(super) fn sculpt_strength_wheel_frame(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    delta_y: f32,
) -> bool {
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
    let center = viewport.center();
    let ctrl = egui::Modifiers {
        ctrl: true,
        command: false,
        ..Default::default()
    };
    let input = egui::RawInput {
        screen_rect: Some(viewport),
        events: vec![
            egui::Event::PointerMoved(center),
            egui::Event::ModifiersChanged(ctrl),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, delta_y),
                phase: egui::TouchPhase::Move,
                modifiers: ctrl,
            },
        ],
        ..Default::default()
    };
    let mut used = false;
    ctx.run_ui(input, |ui| {
        let response = ui.allocate_rect(viewport, egui::Sense::click_and_drag());
        used = app
            .active_context()
            .expect("live test scene")
            .adjust_sculpt_brush_from_wheel(ui.ctx(), &response);
    })
    .drop_without_applying_deltas();
    used
}
