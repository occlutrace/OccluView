//! Tests for world-space scene ray picking.

use glam::{Affine3A, Vec3};

use crate::mesh::{Mesh, Vertex};
use crate::test_support::{simple_triangle_mesh, two_triangle_mesh};

use super::*;

#[test]
fn pick_ray_hits_visible_triangle_surface() {
    let mut s = Scene::new();
    s.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));

    let hit = s.pick_ray(Vec3::new(0.25, 0.25, 10.0), Vec3::NEG_Z);

    let hit = hit.expect("expected surface hit");
    assert!(
        (hit - Vec3::new(0.25, 0.25, 0.0)).length() < 1e-5,
        "hit={hit}"
    );
}

#[test]
fn pick_ray_returns_nearest_visible_hit() {
    let mut s = Scene::new();
    s.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    s.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_transform(Affine3A::from_translation(Vec3::Z * 5.0)),
    );

    let hit = s.pick_ray(Vec3::new(0.25, 0.25, 10.0), Vec3::NEG_Z);

    let hit = hit.expect("expected nearest hit");
    assert!((hit.z - 5.0).abs() < 1e-5, "hit={hit}");
}

#[test]
fn pick_ray_hit_reports_layer_identity_and_triangle_index() {
    let mut s = Scene::new();
    s.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    let layer_index = s.add(
        SceneMesh::new(two_triangle_mesh(None).expect("valid two-triangle mesh"))
            .with_transform(Affine3A::from_translation(Vec3::Z * 5.0)),
    );
    let layer_id = s.meshes()[layer_index].id();

    let hit = s.pick_ray_hit(Vec3::new(2.25, 0.25, 10.0), Vec3::NEG_Z);

    let hit = hit.expect("expected editable face hit");
    assert_eq!(hit.layer_index, layer_index);
    assert_eq!(hit.layer_id, layer_id);
    assert_eq!(hit.triangle_index, 1);
    assert!(
        (hit.point - Vec3::new(2.25, 0.25, 5.0)).length() < 1e-5,
        "hit={hit:?}"
    );
}

#[test]
fn pick_ray_hit_reports_distance_along_the_normalized_ray() {
    let mut scene = Scene::new();
    scene.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_transform(Affine3A::from_translation(Vec3::Z * 5.0)),
    );

    let hit = scene
        .pick_ray_hit(Vec3::new(0.25, 0.25, 10.0), Vec3::NEG_Z)
        .expect("expected surface hit");

    assert!((hit.distance - 5.0).abs() < 1e-5, "hit={hit:?}");
}

#[test]
fn pick_layer_ray_hit_ignores_nearer_non_target_layers() {
    let mut scene = Scene::new();
    let target_index = scene.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    let target_id = scene.meshes()[target_index].id();
    scene.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_transform(Affine3A::from_translation(Vec3::Z * 5.0)),
    );

    let hit = scene.pick_layer_ray_hit(Vec3::new(0.25, 0.25, 10.0), Vec3::NEG_Z, target_id);

    let hit = hit.expect("expected a hit on the requested layer");
    assert_eq!(hit.layer_index, target_index);
    assert_eq!(hit.layer_id, target_id);
    assert!(hit.point.z.abs() < 1e-5, "hit={hit:?}");
}

#[test]
fn pick_layer_ray_hit_rejects_hidden_or_stale_targets() {
    let mut scene = Scene::new();
    let mut target = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    target.visible = false;
    let target_id = target.id();
    scene.add(target);
    let stale_id = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh")).id();

    let origin = Vec3::new(0.25, 0.25, 10.0);
    assert!(
        scene
            .pick_layer_ray_hit(origin, Vec3::NEG_Z, target_id)
            .is_none()
    );
    assert!(
        scene
            .pick_layer_ray_hit(origin, Vec3::NEG_Z, stale_id)
            .is_none()
    );
}

#[test]
fn pick_ray_ignores_hidden_meshes() {
    let mut s = Scene::new();
    let mut hidden = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
        .with_transform(Affine3A::from_translation(Vec3::Z * 5.0));
    hidden.visible = false;
    s.add(hidden);
    s.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));

    let hit = s.pick_ray(Vec3::new(0.25, 0.25, 10.0), Vec3::NEG_Z);

    let hit = hit.expect("expected visible hit");
    assert!(hit.z.abs() < 1e-5, "hit={hit}");
}

#[test]
fn picking_rejects_non_finite_or_zero_length_rays() {
    let mut scene = Scene::new();
    let layer = scene.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    let layer_id = scene.meshes()[layer].id();
    let origin = Vec3::new(0.25, 0.25, 10.0);

    for direction in [
        Vec3::ZERO,
        Vec3::new(f32::INFINITY, 0.0, 0.0),
        Vec3::new(f32::NAN, 0.0, -1.0),
    ] {
        assert!(
            scene.pick_ray_hit(origin, direction).is_none(),
            "direction={direction:?}"
        );
        assert!(
            scene
                .pick_layer_ray_hit(origin, direction, layer_id)
                .is_none(),
            "direction={direction:?}"
        );
    }

    let origin = Vec3::new(f32::NAN, 0.25, 10.0);
    assert!(scene.pick_ray_hit(origin, Vec3::NEG_Z).is_none());
    assert!(
        scene
            .pick_layer_ray_hit(origin, Vec3::NEG_Z, layer_id)
            .is_none()
    );
}

#[test]
fn picking_ignores_point_cloud_layers() {
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    let cloud = SceneMesh::new(Mesh::point_cloud(
        None,
        vec![Vertex::at(Vec3::new(0.25, 0.25, 5.0))],
    ));
    let cloud_id = cloud.id();
    scene.add(cloud);

    let origin = Vec3::new(0.25, 0.25, 10.0);
    let hit = scene
        .pick_ray_hit(origin, Vec3::NEG_Z)
        .expect("the triangle layer is pickable");
    assert_eq!(hit.layer_index, 0);
    assert!(
        scene
            .pick_layer_ray_hit(origin, Vec3::NEG_Z, cloud_id)
            .is_none()
    );
}

#[test]
fn pick_ray_hit_measures_distance_along_a_non_unit_direction() {
    let mut scene = Scene::new();
    scene.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_transform(Affine3A::from_translation(Vec3::Z * 5.0)),
    );

    let hit = scene
        .pick_ray_hit(Vec3::new(0.25, 0.25, 10.0), Vec3::NEG_Z * 4.0)
        .expect("expected surface hit");

    assert!((hit.point.z - 5.0).abs() < 1e-5, "hit={hit:?}");
    assert!((hit.distance - 5.0).abs() < 1e-5, "hit={hit:?}");
}

#[test]
fn pick_ray_hit_accepts_extreme_finite_directions() {
    let mut scene = Scene::new();
    scene.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_transform(Affine3A::from_translation(Vec3::Z * 5.0)),
    );

    for direction in [Vec3::NEG_Z * f32::MAX, Vec3::NEG_Z * f32::MIN_POSITIVE] {
        let hit = scene
            .pick_ray_hit(Vec3::new(0.25, 0.25, 10.0), direction)
            .unwrap_or_else(|| panic!("direction {direction:?} should hit"));
        assert!((hit.point.z - 5.0).abs() < 1e-4, "hit={hit:?}");
        assert!((hit.distance - 5.0).abs() < 1e-4, "hit={hit:?}");
    }
}

#[test]
fn pick_ray_hit_selects_the_lowest_layer_index_on_equal_distances() {
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    scene.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    let second_id = scene.meshes()[1].id();

    let hit = scene
        .pick_ray_hit(Vec3::new(0.25, 0.25, 10.0), Vec3::NEG_Z)
        .expect("expected surface hit");

    assert_eq!(hit.layer_index, 0);
    assert_eq!(hit.layer_id, scene.meshes()[0].id());
    assert_ne!(hit.layer_id, second_id);
}

#[test]
fn pick_ray_hit_applies_a_rotated_layer_transform() {
    let mut scene = Scene::new();
    scene.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_transform(Affine3A::from_rotation_z(std::f32::consts::FRAC_PI_2)),
    );

    let hit = scene
        .pick_ray_hit(Vec3::new(-0.25, 0.25, 10.0), Vec3::NEG_Z)
        .expect("expected the rotated triangle");

    assert!(
        (hit.point - Vec3::new(-0.25, 0.25, 0.0)).length() < 1e-4,
        "point={:?}",
        hit.point
    );
    assert!(
        (hit.distance - 10.0).abs() < 1e-4,
        "distance={}",
        hit.distance
    );
}
