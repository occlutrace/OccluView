//! Black-box tests for the crate's public surface.
#![allow(
    clippy::float_cmp,
    reason = "public-surface tests compare exact constant values"
)]

use glam::Vec3;

use occluview_core::scene::DEFAULT_COLORED_MESH_TINT;
use occluview_core::{
    DEFAULT_UNTEXTURED_MESH_TINT as ROOT_DEFAULT_UNTEXTURED_MESH_TINT, Mesh, Scene as RootScene,
    SceneMesh as RootSceneMesh, SceneMeshId as RootSceneMeshId,
};

#[test]
fn scene_public_surface_stays_reexported_from_core_root_and_scene_module() {
    let mut scene = RootScene::new();
    let layer = RootSceneMesh::new(Mesh::empty());
    let layer_id: RootSceneMeshId = layer.id();
    let _ignored = layer_id.get();

    scene.add(layer.with_tint(ROOT_DEFAULT_UNTEXTURED_MESH_TINT));

    let _clone: occluview_core::scene::Scene = scene.clone();
    let module_layer: occluview_core::scene::SceneMesh = RootSceneMesh::new(Mesh::empty());
    let _module_id: occluview_core::scene::SceneMeshId = module_layer.id();
    assert_eq!(
        occluview_core::scene::DEFAULT_UNTEXTURED_MESH_TINT,
        ROOT_DEFAULT_UNTEXTURED_MESH_TINT
    );

    assert_eq!(scene.meshes().len(), 1);
    assert_eq!(DEFAULT_COLORED_MESH_TINT, [1.0, 1.0, 1.0, 1.0]);
}

#[test]
fn pick_hit_and_overlay_kind_are_reexported_from_core_root_and_scene_module() {
    let layer = RootSceneMesh::new(Mesh::empty());
    let hit: occluview_core::ScenePickHit = occluview_core::scene::ScenePickHit {
        layer_index: 0,
        layer_id: layer.id(),
        triangle_index: 0,
        point: Vec3::ZERO,
        distance: 1.0,
    };
    let kind: occluview_core::OverlayKind = occluview_core::scene::OverlayKind::Measured;

    assert_eq!(hit.layer_id, layer.id());
    assert_eq!(kind, occluview_core::scene::OverlayKind::Measured);
}
