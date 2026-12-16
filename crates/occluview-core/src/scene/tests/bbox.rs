use glam::{Affine3A, Vec3};

use crate::test_support::{quad_mesh, simple_triangle_mesh};

use super::*;

#[test]
fn scene_bbox_unions_visible_meshes() {
    let mut s = Scene::new();
    s.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    s.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_transform(Affine3A::from_translation(Vec3::new(10.0, 0.0, 0.0))),
    );
    let b = s.bbox();
    assert!(!b.is_empty());
    assert_eq!(b.min.x, 0.0);
    assert!((b.max.x - 11.0).abs() < 1e-5, "max.x = {}", b.max.x);
}

#[test]
fn scene_bbox_skips_hidden_meshes() {
    let mut s = Scene::new();
    let i = s.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    s.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_transform(Affine3A::from_translation(Vec3::new(100.0, 0.0, 0.0))),
    );
    s.meshes_mut()[i].visible = false;
    let b = s.bbox();
    assert!(!b.is_empty());
    assert!(b.min.x >= 100.0, "min.x = {}", b.min.x);
}

#[test]
fn scene_bbox_empty_scene() {
    let s = Scene::new();
    assert!(s.bbox().is_empty());
}

#[test]
fn scene_bbox_covers_rotated_layer_corners() {
    let mut scene = Scene::new();
    scene.add(
        SceneMesh::new(quad_mesh(None).expect("valid square mesh"))
            .with_transform(Affine3A::from_rotation_z(std::f32::consts::FRAC_PI_4)),
    );

    let bbox = scene.bbox();

    assert!(
        (bbox.max.x - std::f32::consts::SQRT_2).abs() < 1e-5,
        "max.x = {}",
        bbox.max.x
    );
    assert!(
        (bbox.max.y - std::f32::consts::SQRT_2).abs() < 1e-5,
        "max.y = {}",
        bbox.max.y
    );
    assert!(
        (bbox.min.x + std::f32::consts::SQRT_2).abs() < 1e-5,
        "min.x = {}",
        bbox.min.x
    );
}

#[test]
fn scene_bbox_ignores_visible_meshes_without_geometry() {
    let mut scene = Scene::new();
    scene.add(SceneMesh::default());
    assert!(scene.bbox().is_empty());

    scene.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    let bbox = scene.bbox();
    assert_eq!(bbox.min, Vec3::ZERO);
    assert_eq!(bbox.max, Vec3::new(1.0, 1.0, 0.0));
}
