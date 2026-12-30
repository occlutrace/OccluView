//! Shared app test fixtures: named scenes and layers, pointer and key input, and loads.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Instant;

use eframe::{egui, egui_wgpu};
use glam::Vec3;
use occluview_core::test_support::report_gpu_test_skip;
use occluview_core::{Mesh, Scene, SceneMesh, SceneMeshId, Vertex};

use crate::app::workspace::id::SceneKey;
use crate::live_viewport::{LiveViewport, SharedLiveViewport};
use crate::scene_loading::{PendingSceneLoad, SceneLoadMode};

use super::{OccluViewApp, SceneContext};

/// A live viewport on this machine's adapter, or `None` with the skip reported.
pub(super) fn live_viewport_on_gpu(
    test_name: &str,
) -> Option<(egui_wgpu::RenderState, SharedLiveViewport)> {
    let config = egui_wgpu::WgpuConfiguration::default();
    let instance = pollster::block_on(config.wgpu_setup.new_instance());
    let state = match pollster::block_on(egui_wgpu::RenderState::create(
        &config,
        &instance,
        None,
        egui_wgpu::RendererOptions::default(),
    )) {
        Ok(state) => state,
        Err(error) => {
            report_gpu_test_skip(test_name, &format!("GPU initialization failed: {error:?}"));
            return None;
        }
    };
    match LiveViewport::from_render_state(&state, 1) {
        Ok(viewport) => Some((state, viewport)),
        Err(error) => {
            report_gpu_test_skip(test_name, &format!("live viewport init failed: {error:?}"));
            None
        }
    }
}

pub(super) fn test_app(_name: &str) -> OccluViewApp {
    OccluViewApp::new_for_tests(egui::Context::default())
}

fn named_mesh(name: &str, x_offset: f32) -> Mesh {
    Mesh::new(
        Some(name.to_string()),
        vec![
            Vertex::at(Vec3::new(x_offset, 0.0, 0.0)),
            Vertex::at(Vec3::new(x_offset + 1.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(x_offset, 1.0, 0.0)),
        ],
        vec![0, 1, 2],
    )
    .expect("test mesh")
}

pub(super) fn named_scene(name: &str, x_offset: f32) -> Scene {
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(named_mesh(name, x_offset)));
    scene
}

pub(super) fn push_named_layer(scene: &mut Scene, name: &str, x_offset: f32) -> SceneMeshId {
    let entry = SceneMesh::new(named_mesh(name, x_offset));
    let id = entry.id();
    scene.add(entry);
    id
}

fn scene_mesh_names(scene: Option<&Scene>) -> Vec<String> {
    scene
        .map(|scene| {
            scene
                .meshes()
                .iter()
                .map(|entry| entry.mesh.name().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn scene_names(app: &OccluViewApp) -> Vec<String> {
    scene_mesh_names(app.workspace.scenes[0].document.scene.as_deref())
}

pub(super) fn scene_names_for_context(context: &SceneContext<'_>) -> Vec<String> {
    scene_mesh_names(context.document.scene.as_deref())
}

/// Build a pending load for scene 0 with `scene` already sent through its channel.
pub(super) fn delivered_load(
    app: &OccluViewApp,
    scene: Scene,
    mode: SceneLoadMode,
    path: &str,
) -> PendingSceneLoad {
    delivered_load_for(
        app.workspace.scenes[0].key,
        app.workspace.scenes[0].document.content_revision,
        scene,
        mode,
        path,
    )
}

/// Build a pending load for `scene_key` at `content_revision_at_request` with `scene` already sent.
pub(super) fn delivered_load_for(
    scene_key: SceneKey,
    content_revision_at_request: u64,
    scene: Scene,
    mode: SceneLoadMode,
    path: &str,
) -> PendingSceneLoad {
    let (sender, receiver) = mpsc::channel();
    sender
        .send(Ok(scene))
        .expect("the channel was just created");
    PendingSceneLoad {
        paths: vec![PathBuf::from(path)],
        source: if mode == SceneLoadMode::Append {
            "add"
        } else {
            "open"
        },
        mode,
        started_at: Instant::now(),
        receiver,
        requested_at: Instant::now(),
        superseded: false,
        scene_key,
        content_revision_at_request,
        dirty_at_request: false,
    }
}

const SCREEN_SIZE: egui::Vec2 = egui::vec2(800.0, 600.0);

pub(super) fn key_event(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

pub(super) fn point_wheel(delta: egui::Vec2, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta,
        phase: egui::TouchPhase::Move,
        modifiers,
    }
}

pub(super) fn raw_input(mut events: Vec<egui::Event>) -> egui::RawInput {
    if let Some(modifiers) = events.iter().find_map(|event| match event {
        egui::Event::MouseWheel { modifiers, .. } => Some(*modifiers),
        _ => None,
    }) {
        events.insert(0, egui::Event::ModifiersChanged(modifiers));
    }
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN_SIZE)),
        events,
        ..Default::default()
    }
}
