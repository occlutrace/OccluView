//! Tests for scene mesh layer management.

use std::sync::Arc;

use glam::{Affine3A, Vec3};

use crate::test_support::simple_triangle_mesh;

use super::*;

#[test]
fn empty_scene_has_no_meshes() {
    let s = Scene::new();
    assert_eq!(s.meshes().len(), 0);
    assert_eq!(s.visible_count(), 0);
}

#[test]
fn add_two_meshes_for_upper_lower() {
    let mut s = Scene::new();
    s.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_tint([0.6, 0.8, 1.0, 1.0]),
    );
    s.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_tint([1.0, 0.7, 0.6, 1.0]),
    );
    assert_eq!(s.meshes().len(), 2);
    assert_eq!(s.visible_count(), 2);
}

#[test]
fn insert_past_the_end_appends_and_returns_the_clamped_index() {
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    let inserted = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    let inserted_id = inserted.id();

    assert_eq!(scene.insert(7, inserted), 1);
    assert_eq!(scene.meshes().len(), 2);
    assert_eq!(scene.meshes()[1].id(), inserted_id);
}

#[test]
fn insert_at_an_existing_index_shifts_later_layers() {
    let mut scene = Scene::new();
    let first = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    let first_id = first.id();
    let later = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    let later_id = later.id();
    scene.add(first);
    scene.add(later);

    let inserted = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    let inserted_id = inserted.id();
    assert_eq!(scene.insert(1, inserted), 1);

    assert_eq!(scene.meshes()[0].id(), first_id);
    assert_eq!(scene.meshes()[1].id(), inserted_id);
    assert_eq!(scene.meshes()[2].id(), later_id);
}

#[test]
fn new_scene_mesh_uses_dental_stone_tint() {
    let entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    assert_eq!(entry.tint, DEFAULT_UNTEXTURED_MESH_TINT);
}

#[test]
fn colored_scene_mesh_uses_neutral_tint() {
    let entry = SceneMesh::new(colored_tri());
    assert_eq!(entry.tint, DEFAULT_COLORED_MESH_TINT);
}

#[test]
fn textured_scene_mesh_uses_neutral_tint() {
    let entry = SceneMesh::new(textured_tri());
    assert_eq!(entry.tint, DEFAULT_COLORED_MESH_TINT);
}

#[test]
fn opacity_is_clamped() {
    let e = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh")).with_opacity(5.0);
    assert_eq!(e.opacity, 1.0);
    let e = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh")).with_opacity(-1.0);
    assert_eq!(e.opacity, 0.0);
}

#[test]
fn wireframe_overlay_defaults_off_and_can_be_enabled() {
    let e = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    assert!(!e.wireframe);
    let e = e.with_wireframe(true);
    assert!(e.wireframe);
}

#[test]
fn hide_affects_visible_count() {
    let mut s = Scene::new();
    let i = s.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    s.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    s.meshes_mut()[i].visible = false;
    assert_eq!(s.visible_count(), 1);
}

#[test]
fn remove_drops_requested_entry() {
    let mut s = Scene::new();
    let first = s.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    let second = s.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_tint([1.0, 0.7, 0.6, 1.0]),
    );
    let remaining_id = s.meshes()[second].id();

    let removed = s.remove(first).expect("entry removed");

    assert_eq!(removed.tint, DEFAULT_UNTEXTURED_MESH_TINT);
    assert_eq!(s.meshes().len(), 1);
    assert_eq!(s.meshes()[0].tint, [1.0, 0.7, 0.6, 1.0]);
    assert_eq!(s.meshes()[0].id(), remaining_id);
    assert!(
        s.remove(second).is_none(),
        "index is now out of date after removal"
    );
}

#[test]
fn scene_mesh_ids_are_stable_across_clone_remove_and_append() {
    let mut first_scene = Scene::new();
    first_scene.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    first_scene.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    let first_id = first_scene.meshes()[0].id();
    let second_id = first_scene.meshes()[1].id();

    assert_ne!(first_id, second_id);
    assert_eq!(first_scene.clone().meshes()[0].id(), first_id);

    let removed = first_scene.remove(0).expect("first layer removed");
    assert_eq!(removed.id(), first_id);
    assert_eq!(first_scene.meshes()[0].id(), second_id);

    let mut second_scene = Scene::new();
    second_scene.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    let appended_id = second_scene.meshes()[0].id();
    first_scene.append_scene(second_scene);

    assert_eq!(first_scene.meshes()[0].id(), second_id);
    assert_eq!(first_scene.meshes()[1].id(), appended_id);
    assert_ne!(first_scene.meshes()[0].id(), first_scene.meshes()[1].id());
}

#[test]
fn append_scene_keeps_existing_order_and_appends_new_entries() {
    let mut s = Scene::new();
    s.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_tint([1.0, 1.0, 1.0, 1.0]),
    );

    let mut other = Scene::new();
    other.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_tint([0.82, 0.90, 1.0, 1.0]),
    );
    other.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_tint([1.0, 0.88, 0.78, 1.0]),
    );

    s.append_scene(other);

    assert_eq!(s.meshes().len(), 3);
    assert_eq!(s.meshes()[0].tint, [1.0, 1.0, 1.0, 1.0]);
    assert_eq!(s.meshes()[1].tint, [0.82, 0.90, 1.0, 1.0]);
    assert_eq!(s.meshes()[2].tint, [1.0, 0.88, 0.78, 1.0]);
}

#[test]
fn append_scene_preserves_existing_scene_settings() {
    let mut s = Scene::new();
    s.background = [0.1, 0.2, 0.3, 1.0];

    let mut other = Scene::new();
    other.background = [0.9, 0.8, 0.7, 1.0];
    other.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));

    s.append_scene(other);

    assert_eq!(s.background, [0.1, 0.2, 0.3, 1.0]);
}

#[test]
fn cloning_a_scene_shares_layer_geometry() {
    let mut scene = Scene::new();
    let entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    let mesh = Arc::clone(&entry.mesh);
    scene.add(entry);

    let cloned = scene.clone();

    assert!(
        Arc::ptr_eq(&mesh, &scene.meshes()[0].mesh),
        "the original entry must still hold the same geometry"
    );
    assert!(
        Arc::ptr_eq(&scene.meshes()[0].mesh, &cloned.meshes()[0].mesh),
        "a cloned scene must share the geometry, not copy it"
    );
    assert_eq!(Arc::strong_count(&mesh), 3, "one handle per owner");
}

#[test]
fn cloning_a_scene_copies_metadata_independently() {
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    scene.meshes_mut()[0].transform = Affine3A::from_translation(Vec3::new(4.0, 0.0, 0.0));

    let mut cloned = scene.clone();
    cloned.meshes_mut()[0].transform = Affine3A::IDENTITY;

    assert_ne!(
        scene.meshes()[0].transform,
        cloned.meshes()[0].transform,
        "editing the clone's pose must not move the original"
    );
    assert!(
        Arc::ptr_eq(&scene.meshes()[0].mesh, &cloned.meshes()[0].mesh),
        "and must not have copied the geometry to do it"
    );
}
