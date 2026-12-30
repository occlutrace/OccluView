//! Input ownership for the sculpt brush and align tool: hotkey routing,
//! pointer and overlay gates, and how modifiers shape a queued brush sample.
#![expect(clippy::float_cmp, reason = "tests compare strengths exactly")]

mod gesture_routing;
mod modifier_capture;
mod overlay_reentry;
mod press_preparation;
mod test_support;

use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use eframe::egui;
use glam::{Affine3A, Quat, Vec3};

use occluview_core::{Camera, Mesh, Scene, SceneMesh, Vertex};
use occluview_mesh_edit::mesh_edit_buffers_from_mesh;
use occluview_render::PreparedSceneTopology;

use crate::app::OccluViewApp;
use crate::app::test_support::test_app;
use crate::mesh_editor::overlay::EditorTab;
use crate::sculpt::kernel::BrushSession;
use crate::sculpt::tool::{SculptSession, SculptToolKind};
use crate::sculpt::worker::SculptWorker;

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
    assert!(
        app.workspace.scenes[0]
            .document
            .edit_mode
            .begin_face_selection(entry, &scene)
    );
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
    SculptWorker::spawn_for_tests(SculptSession {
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
        standby: occluview_tools::sculpt::tool::StandbyVertices::default(),
    })
}

fn drain_sculpt_worker(app: &mut OccluViewApp, ctx: &egui::Context, failure_message: &str) {
    drain_sculpt_worker_until(app, ctx, failure_message, |_| true);
}

fn drain_sculpt_worker_until(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    failure_message: &str,
    done: impl Fn(&OccluViewApp) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        app.active_context()
            .expect("live test scene")
            .poll_sculpt_worker(ctx);
        if done(app)
            && app.workspace.scenes[0]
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
