//! Shared fixtures and helpers for the layer-edit test modules.

use glam::{Affine3A, Vec3};

use occluview_core::{Mesh, Scene, SceneMesh, ScenePickHit, Vertex};
use occluview_mesh_edit::FaceSelection;

use crate::edit_mode::{EditModeCommand, EditModeController};
use crate::layer_actions::{LayerContextAction, LayerContextApply, LayerContextRequest};

use super::cut_separate::apply_separate_selected_components;
use super::apply_visible_selected_face_mesh_edit_action_for_test;
use super::selection_ops::apply_selection_action;
use super::undo_redo::apply_layer_undo;
use super::SelectedFaceEditContext;

fn vertex(x: f32, y: f32, z: f32) -> Vertex {
    Vertex::at(Vec3::new(x, y, z))
}

fn scene_with_islands() -> Option<Scene> {
    let mesh = Mesh::new(
        Some("scan".into()),
        vec![
            vertex(0.0, 0.0, 0.0),
            vertex(1.0, 0.0, 0.0),
            vertex(0.0, 1.0, 0.0),
            vertex(1.0, 1.0, 0.0),
            vertex(4.0, 0.0, 0.0),
            vertex(5.0, 0.0, 0.0),
            vertex(4.0, 1.0, 0.0),
        ],
        vec![0, 1, 2, 1, 3, 2, 4, 5, 6],
    );
    assert!(mesh.is_ok(), "valid test mesh should construct");
    let Ok(mesh) = mesh else {
        return None;
    };
    let mut scene = Scene::new();
    scene.add(
        SceneMesh::new(mesh)
            .with_transform(Affine3A::from_translation(Vec3::new(3.0, 2.0, 1.0)))
            .with_tint([0.2, 0.3, 0.4, 1.0])
            .with_opacity(0.42)
            .with_wireframe(true),
    );
    Some(scene)
}

fn scene_with_two_triangles() -> Option<Scene> {
    let mesh = Mesh::new(
        Some("scan".into()),
        vec![
            vertex(0.0, 0.0, 0.0),
            vertex(1.0, 0.0, 0.0),
            vertex(0.0, 1.0, 0.0),
            vertex(2.0, 0.0, 0.0),
            vertex(3.0, 0.0, 0.0),
            vertex(2.0, 1.0, 0.0),
        ],
        vec![0, 1, 2, 3, 4, 5],
    )
    .ok()?;
    let mut scene = Scene::new();
    scene.add(
        SceneMesh::new(mesh)
            .with_transform(Affine3A::from_translation(Vec3::new(3.0, 2.0, 1.0)))
            .with_tint([0.2, 0.3, 0.4, 1.0])
            .with_opacity(0.42)
            .with_wireframe(true),
    );
    Some(scene)
}

/// One-layer scene named "commit" with a two-triangle quad.
fn commit_scene() -> Option<Scene> {
    let mesh = Mesh::new(
        Some("commit".into()),
        vec![
            vertex(0.0, 0.0, 0.0),
            vertex(1.0, 0.0, 0.0),
            vertex(0.0, 1.0, 0.0),
            vertex(1.0, 1.0, 0.0),
        ],
        vec![0, 1, 2, 1, 3, 2],
    )
    .ok()?;
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    Some(scene)
}

fn assert_same_color(left: [f32; 4], right: [f32; 4]) {
    assert!(
        left.into_iter()
            .zip(right)
            .all(|(lhs, rhs)| lhs.to_bits() == rhs.to_bits()),
        "colors differ: left={left:?}, right={right:?}"
    );
}

fn request(scene: &Scene, index: usize, action: LayerContextAction) -> LayerContextRequest {
    LayerContextRequest {
        index,
        layer_id: scene.meshes()[index].id(),
        action,
    }
}

fn clean_tetrahedron() -> Option<Mesh> {
    Mesh::new(
        Some("tetra".into()),
        vec![
            vertex(0.0, 0.0, 0.0),
            vertex(1.0, 0.0, 0.0),
            vertex(0.0, 1.0, 0.0),
            vertex(0.0, 0.0, 1.0),
        ],
        vec![0, 2, 1, 0, 1, 3, 1, 2, 3, 0, 3, 2],
    )
    .ok()
}

fn batch_scene_with_two_layers() -> Option<Scene> {
    let mesh_a = Mesh::new(
        Some("A".into()),
        vec![
            vertex(0.0, 0.0, 0.0),
            vertex(1.0, 0.0, 0.0),
            vertex(0.0, 1.0, 0.0),
            vertex(2.0, 0.0, 0.0),
            vertex(3.0, 0.0, 0.0),
            vertex(2.0, 1.0, 0.0),
        ],
        vec![0, 1, 2, 3, 4, 5],
    )
    .ok()?;
    let mesh_b = Mesh::new(
        Some("B".into()),
        vec![
            vertex(0.0, 0.0, 1.0),
            vertex(1.0, 0.0, 1.0),
            vertex(0.0, 1.0, 1.0),
            vertex(2.0, 0.0, 1.0),
            vertex(3.0, 0.0, 1.0),
            vertex(2.0, 1.0, 1.0),
        ],
        vec![0, 1, 2, 3, 4, 5],
    )
    .ok()?;
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh_a));
    scene.add(SceneMesh::new(mesh_b));
    Some(scene)
}

fn select_batch_faces(scene: &Scene, edit_mode: &mut EditModeController, triangle: usize) {
    for (index, entry) in scene.meshes().iter().enumerate() {
        assert!(edit_mode.select_face_hit(
            scene,
            ScenePickHit {
                layer_index: index,
                layer_id: entry.id(),
                triangle_index: triangle,
                point: Vec3::ZERO,
                distance: 1.0,
            },
        ));
    }
}

fn batch_scene_signature(scene: &Scene) -> Vec<(u64, usize, Vec<u32>, bool)> {
    scene
        .meshes()
        .iter()
        .map(|entry| {
            (
                entry.id().get(),
                entry.mesh.triangle_count(),
                entry.mesh.indices().to_vec(),
                entry.visible,
            )
        })
        .collect()
}

fn apply_batch(
    scene: &mut Scene,
    edit_mode: &mut EditModeController,
    action: LayerContextAction,
) -> Option<LayerContextApply> {
    let result = apply_visible_selected_face_mesh_edit_action_for_test(scene, edit_mode, action);
    assert!(result.is_ok(), "visible batch edit failed: {result:?}");
    result.ok().map(|outcome| outcome.apply)
}

/// Triangulated `cols`x`rows` quad grid on a gentle paraboloid.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::expect_used
)]
fn grid_mesh(cols: usize, rows: usize) -> Mesh {
    let mut vertices = Vec::with_capacity((cols + 1) * (rows + 1));
    for y in 0..=rows {
        for x in 0..=cols {
            let fx = x as f32;
            let fy = y as f32;
            let fz = 0.01 * (fx * fx + fy * fy);
            vertices.push(Vertex::at(Vec3::new(fx, fy, fz)));
        }
    }
    let stride = cols + 1;
    let mut indices = Vec::with_capacity(2 * cols * rows * 3);
    for y in 0..rows {
        for x in 0..cols {
            let a = (y * stride + x) as u32;
            let b = a + 1;
            let c = a + stride as u32;
            let d = c + 1;
            indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    Mesh::new(Some("grid".into()), vertices, indices).expect("valid grid mesh")
}

fn scene_with_mesh(mesh: Mesh) -> Scene {
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    scene
}

fn separate_directly(
    scene: &mut Scene,
    selection: &FaceSelection,
    edit_mode: &mut EditModeController,
) -> usize {
    let layer_id = scene.meshes()[0].id();
    let token = edit_mode
        .begin_scene_edit(scene, layer_id, EditModeCommand::SeparateSelectedComponents)
        .expect("scene edit token");
    let context = SelectedFaceEditContext {
        index: 0,
        layer_id,
        token,
    };
    apply_separate_selected_components(scene, context, selection, edit_mode).expect("separate ok");
    scene.meshes().len()
}

/// Expand a mesh into STL-style soup: three fresh vertices per triangle.
/// Separate must weld it back to the true island count before splitting.
#[expect(clippy::cast_possible_truncation, clippy::expect_used)]
fn explode_mesh_to_soup(mesh: &Mesh) -> Mesh {
    let mut vertices = Vec::with_capacity(mesh.indices().len());
    let mut indices = Vec::with_capacity(mesh.indices().len());
    for &vi in mesh.indices() {
        indices.push(vertices.len() as u32);
        vertices.push(mesh.vertices()[vi as usize]);
    }
    Mesh::new(Some("soup".into()), vertices, indices).expect("valid soup mesh")
}

mod batch;

mod commit;

mod context;

mod holes;

mod operations;

mod repair;

mod structural;

mod structural_perf;
