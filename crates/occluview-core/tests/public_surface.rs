//! Black-box tests for the crate's public surface.

use occluview_core::scene::DEFAULT_COLORED_MESH_TINT;
use occluview_core::{
    DEFAULT_UNTEXTURED_MESH_TINT as ROOT_DEFAULT_UNTEXTURED_MESH_TINT, Mesh,
    Scene as RootScene, SceneMesh as RootSceneMesh, SceneMeshId as RootSceneMeshId,
};

#[test]
fn scene_public_surface_stays_reexported_from_core_root_and_scene_module() {
    let mut scene = RootScene::new();
    let layer = RootSceneMesh::new(Mesh::empty());
    let layer_id: RootSceneMeshId = layer.id();
    let _ = layer_id.get();

    scene.add(layer.with_tint(ROOT_DEFAULT_UNTEXTURED_MESH_TINT));

    assert_eq!(scene.meshes().len(), 1);
    assert_eq!(DEFAULT_COLORED_MESH_TINT, [1.0, 1.0, 1.0, 1.0]);
}
