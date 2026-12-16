use std::mem::size_of;
use std::sync::Arc;

use glam::Vec3;

use crate::mesh::{Mesh, Vertex};
use crate::test_support::simple_triangle_mesh;

use super::*;

#[test]
fn scene_memory_estimate_includes_each_layers_mesh_texture_and_overlay() {
    let first_mesh = textured_tri();
    let first_mesh_bytes = first_mesh.estimated_memory_bytes();
    let second_mesh = simple_triangle_mesh(None).expect("valid mesh");
    let second_mesh_bytes = second_mesh.estimated_memory_bytes();
    assert!(
        first_mesh_bytes >= second_mesh_bytes + 4,
        "the textured mesh accounts for its four RGBA bytes"
    );
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(first_mesh).with_overlay(
        OverlayKind::Paint,
        Some(Arc::new(vec![[255, 0, 0, 128]; 3])),
    ));
    scene.add(SceneMesh::new(second_mesh));

    assert!(
        scene.estimated_memory_bytes() >= first_mesh_bytes + second_mesh_bytes + 12,
        "textures, layer overlays, and every retained layer are included"
    );
    let mut plain_scene = Scene::new();
    plain_scene.add(SceneMesh::new(textured_tri()));
    plain_scene.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    assert_eq!(
        scene.estimated_memory_bytes() - plain_scene.estimated_memory_bytes(),
        12,
        "the paint overlay's three RGBA entries are included"
    );
}

#[test]
fn scene_memory_estimate_includes_render_residency_for_each_layer() {
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::new(1.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(0.0, 1.0, 0.0)),
        ],
        [0, 1, 2].repeat(64),
    )
    .expect("valid mesh");
    let mesh_bytes = mesh.estimated_memory_bytes();
    let renderer_bytes = mesh.estimated_gpu_memory_bytes(true);
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));

    assert!(
        scene.estimated_memory_bytes() >= mesh_bytes + renderer_bytes,
        "scene admission reserves GPU geometry and the wireframe buffer"
    );
    assert!(
        scene.estimated_memory_bytes()
            >= mesh_bytes + renderer_bytes + size_of::<SceneMesh>() as u64,
        "the scene layer vector allocation is included"
    );
}
