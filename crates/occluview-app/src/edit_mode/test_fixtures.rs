//! Fixtures shared by the edit-mode tests.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "Shared edit fixtures assert setup with expect and panic."
)]

use std::f32::consts::TAU;

use glam::Vec3;
use occluview_core::{
    Camera, CameraProjection, Mesh, Scene, SceneMesh, SceneMeshId, ScenePickHit, Vertex,
};

use super::face_selection::{FaceSelectionState, ScreenPolygonSelectionRequest};

pub(super) fn pick_hit(
    layer_index: usize,
    layer_id: SceneMeshId,
    triangle_index: usize,
) -> ScenePickHit {
    ScenePickHit {
        layer_index,
        layer_id,
        triangle_index,
        point: Vec3::ZERO,
        distance: 1.0,
    }
}

pub(super) fn ortho_camera() -> Camera {
    Camera {
        target: Vec3::ZERO,
        orbit_pivot: Vec3::ZERO,
        distance: 100.0,
        yaw: 0.0,
        pitch: 0.0,
        orientation: None,
        projection: CameraProjection::Orthographic,
        orthographic_height: 100.0,
        fovy: 45.0_f32.to_radians(),
        near: 0.1,
        far: 10_000.0,
    }
}

pub(super) fn viewport_rect() -> egui::Rect {
    egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0))
}

pub(super) fn box_polygon(min: egui::Pos2, max: egui::Pos2) -> Vec<egui::Pos2> {
    vec![min, egui::pos2(max.x, min.y), max, egui::pos2(min.x, max.y)]
}

/// Flat +z grid, `side` cells per axis and `2 * extent` across, wound toward +z.
pub(super) fn grid_mesh(side: u32, extent: f32, name: &str) -> Mesh {
    let side_f = f32::from(u16::try_from(side).unwrap_or(1)).max(1.0);
    let mut vertices = Vec::new();
    for iy in 0..=side {
        for ix in 0..=side {
            let fx = (f32::from(u16::try_from(ix).unwrap_or(0)) / side_f) * 2.0 * extent - extent;
            let fy = (f32::from(u16::try_from(iy).unwrap_or(0)) / side_f) * 2.0 * extent - extent;
            vertices.push(Vertex::at(Vec3::new(fx, fy, 0.0)));
        }
    }
    let mut indices = Vec::new();
    let stride = side + 1;
    for y in 0..side {
        for x in 0..side {
            let base = y * stride + x;
            indices.extend_from_slice(&[base, base + 1, base + stride]);
            indices.extend_from_slice(&[base + 1, base + stride + 1, base + stride]);
        }
    }
    Mesh::new(Some(name.to_string()), vertices, indices).expect("valid grid fixture")
}

// Run one supplied outline over `mesh` and return (selected, total).
pub(super) fn polygon_selected(
    mesh: Mesh,
    camera: &Camera,
    polygon: &[egui::Pos2],
    through_mesh: bool,
) -> (usize, usize) {
    let triangle_count = mesh.triangle_count();
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[layer_index].id();
    let Some(mut selection) = FaceSelectionState::empty_for_layer(layer_id, triangle_count) else {
        return (0, triangle_count);
    };
    let viewport = viewport_rect();
    selection
        .select_screen_polygon(
            &scene,
            camera,
            ScreenPolygonSelectionRequest {
                viewport_rect: viewport,
                polygon_px: polygon,
                unmark: false,
                through_mesh,
            },
        )
        .unwrap_or(false);
    (selection.selected_count(), triangle_count)
}

fn circular_lasso(point_count: u32, radius: f32) -> Vec<egui::Pos2> {
    let center = egui::pos2(200.0, 200.0);
    let point_count_f = f32::from(u16::try_from(point_count).unwrap_or(1)).max(1.0);
    (0..point_count)
        .map(|i| {
            let theta = TAU * (f32::from(u16::try_from(i).unwrap_or(0)) / point_count_f);
            egui::pos2(
                center.x + radius * theta.cos(),
                center.y + radius * theta.sin(),
            )
        })
        .collect()
}

/// A 180k-triangle grid scene plus the camera and viewport the lasso tests use.
pub(super) fn dense_lasso_fixture() -> (Scene, SceneMeshId, Camera, egui::Rect) {
    let mesh = grid_mesh(300, 40.0, "perf");
    let mut scene = Scene::new();
    let layer_index = scene.add(SceneMesh::new(mesh));
    let layer_id = scene.meshes()[layer_index].id();
    let camera = ortho_camera();
    let viewport = viewport_rect();
    (scene, layer_id, camera, viewport)
}

pub(super) fn lasso_over_dense_mesh(
    scene: &Scene,
    layer_id: SceneMeshId,
    camera: &Camera,
    viewport: egui::Rect,
    radius: f32,
) -> FaceSelectionState {
    let Some(layer) = scene.meshes().iter().find(|entry| entry.id() == layer_id) else {
        panic!("dense fixture layer must exist");
    };
    let triangle_count = layer.mesh.triangle_count();
    let lasso = circular_lasso(200, radius);
    let Some(mut selection) = FaceSelectionState::empty_for_layer(layer_id, triangle_count) else {
        panic!("required test setup or expected result was missing");
    };
    let changed = selection.select_screen_polygon(
        scene,
        camera,
        ScreenPolygonSelectionRequest {
            viewport_rect: viewport,
            polygon_px: &lasso,
            unmark: false,
            through_mesh: true,
        },
    );
    assert_eq!(changed, Some(true));
    selection
}
