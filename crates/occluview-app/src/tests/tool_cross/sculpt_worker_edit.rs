//! Worker completion integration with the app edit-mode session and history.

use std::sync::{Arc, RwLock};
use std::time::Duration;

use glam::Affine3A;
use occluview_core::test_support::quad_mesh;
use occluview_core::{Mesh, Scene, SceneMesh};
use occluview_mesh_edit::mesh_edit_buffers_from_mesh;
use occluview_render::PreparedSceneTopology;
use occluview_tools::sculpt::kernel::test_support::BrushStroke;
use occluview_tools::sculpt::kernel::{BrushMode, BrushSession};
use occluview_tools::sculpt::tool::{SculptSession, mean_uniform_scale};
use occluview_tools::sculpt::worker::{SculptCompletion, SculptWorker};

use crate::edit_mode::{BusyFinish, EditModeCommand, EditModeController};

fn session_for(mesh: &Mesh) -> SculptSession {
    let entry = SceneMesh::new(mesh.clone());
    let layer_id = entry.id();
    mesh.warm_bvh();
    let brush = BrushSession::prepare(&mesh_edit_buffers_from_mesh(mesh)).expect("prepare");
    SculptSession {
        layer_id,
        topology_id: mesh.topology_id(),
        session: brush,
        base_mesh: Arc::new(mesh.clone()),
        shadow: Arc::new(RwLock::new(mesh.vertices().to_vec())),
        topology: PreparedSceneTopology::from_mesh(mesh),
        world_to_local: Affine3A::IDENTITY,
        local_per_world: mean_uniform_scale(&Affine3A::IDENTITY),
        dirty_stroke: false,
        topology_dirty_stroke: false,
        stroke_start_mesh: None,
        standby: occluview_tools::sculpt::tool::StandbyVertices::default(),
    }
}

#[test]
fn repeated_completions_survive_scene_and_edit_state_commit() {
    let mesh = quad_mesh(Some("worker-test")).expect("test mesh");
    let worker = SculptWorker::spawn(session_for(&mesh));
    let stroke = BrushStroke {
        center: [0.0, 0.0, 0.0],
        radius_mm: 2.0,
        strength: 1.0,
        view_dir: [0.0, 0.0, -1.0],
    };
    let mesh = quad_mesh(Some("scene-commit-test")).expect("scene mesh");
    let entry = SceneMesh::new(mesh);
    let layer_id = entry.id();
    let mut scene = Scene::new();
    scene.add(entry);
    let mut edit_mode = EditModeController::new(8, 1_000_000);

    for _ in 0..4 {
        assert!(worker.try_apply(stroke, BrushMode::Add));
        assert!(worker.finish_stroke());
        let SculptCompletion { mesh, undo, .. } = worker
            .wait_take_completion(Duration::from_secs(2))
            .expect("sculpt worker did not complete the stroke");
        let current = scene
            .meshes()
            .iter()
            .find(|entry| entry.id() == layer_id)
            .expect("scene layer")
            .clone();
        let token = edit_mode
            .begin_sculpt_edit(&current, undo, EditModeCommand::Sculpt)
            .expect("edit state accepts the next completion");
        scene
            .meshes_mut()
            .iter_mut()
            .find(|entry| entry.id() == layer_id)
            .expect("scene layer")
            .mesh = Arc::clone(&mesh);
        edit_mode.sync_to_scene(&scene);
        assert_eq!(
            edit_mode.finish_layer_edit_success(token),
            BusyFinish::Applied
        );
    }
}
