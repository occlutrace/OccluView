//! Tests for scene plane sections.

use std::sync::Arc;

use glam::{Affine3A, DVec3, Quat, Vec3};

use occluview_core::{Mesh, Scene, SceneMesh, Vertex};

use super::*;

/// Closed unit cube [0,1]^3 with two triangles per face.
fn cube() -> Mesh {
    let corner = |x: f32, y: f32, z: f32| Vertex::at(Vec3::new(x, y, z));
    let vertices = vec![
        corner(0.0, 0.0, 0.0),
        corner(1.0, 0.0, 0.0),
        corner(1.0, 1.0, 0.0),
        corner(0.0, 1.0, 0.0),
        corner(0.0, 0.0, 1.0),
        corner(1.0, 0.0, 1.0),
        corner(1.0, 1.0, 1.0),
        corner(0.0, 1.0, 1.0),
    ];
    let indices = vec![
        0, 1, 2, 0, 2, 3, 4, 6, 5, 4, 7, 6, 0, 5, 1, 0, 4, 5, 3, 2, 6, 3, 6, 7, 0, 3, 7, 0, 7, 4,
        1, 5, 6, 1, 6, 2,
    ];
    Mesh::new(None, vertices, indices).expect("valid cube")
}

fn xplane(distance: f32) -> SectionPlane {
    SectionPlane::new(Vec3::X, distance).expect("unit normal")
}

fn scene_with(mesh: Mesh) -> Scene {
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));
    scene
}

#[test]
fn cube_layer_yields_one_closed_contour() {
    let scene = scene_with(cube());
    let section = SceneSection::compute(&scene, xplane(0.5));
    assert_eq!(section.per_layer.len(), 1);
    let layer = &section.per_layer[0];
    assert_eq!(layer.polylines.len(), 1);
    assert!(layer.polylines[0].closed);
    assert!(layer.polylines[0].points.iter().all(|p| p.x == 0.5));
}

#[test]
fn small_layer_scale_contract_regression() {
    let mut scene = Scene::new();
    let scale = 1.0e-7;
    scene.add(SceneMesh::new(cube()).with_transform(Affine3A::from_scale(Vec3::splat(scale))));
    let section = SceneSection::compute(&scene, xplane(0.5 * scale));
    assert_eq!(section.per_layer.len(), 1, "nonzero scale has a contour");
    let lines = &section.per_layer[0].polylines;
    assert_eq!(lines.len(), 1);
    assert!(lines[0].closed);
    for point in &lines[0].points {
        assert!((point.x - f64::from(0.5 * scale)).abs() < 1.0e-12);
    }
}

#[test]
fn translated_layer_translates_the_contour() {
    let base = SceneSection::compute(&scene_with(cube()), xplane(0.5));

    let shift = Vec3::new(3.0, -2.0, 1.5);
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(cube()).with_transform(Affine3A::from_translation(shift)));
    // Translate the plane by n·shift so the contour rides along with it.
    let moved = SceneSection::compute(&scene, xplane(0.5 + Vec3::X.dot(shift)));

    assert_eq!(base.per_layer.len(), 1);
    assert_eq!(moved.per_layer.len(), 1);
    let delta = DVec3::new(f64::from(shift.x), f64::from(shift.y), f64::from(shift.z));
    let base_lines = &base.per_layer[0].polylines;
    let moved_lines = &moved.per_layer[0].polylines;
    assert_eq!(base_lines.len(), moved_lines.len());
    for (b, m) in base_lines.iter().zip(moved_lines) {
        assert_eq!(b.points.len(), m.points.len());
        for (bp, mp) in b.points.iter().zip(&m.points) {
            assert_eq!(*mp, *bp + delta);
        }
    }
}

#[test]
fn point_cloud_layers_are_skipped() {
    let cloud = Mesh::point_cloud(None, vec![Vertex::at(Vec3::ZERO), Vertex::at(Vec3::X)]);
    let section = SceneSection::compute(&scene_with(cloud), xplane(0.5));
    assert!(section.per_layer.is_empty());
}

#[test]
fn cache_reuses_until_geometry_transform_or_plane_changes() {
    let scene = scene_with(cube());
    let mut cache = SectionCache::new();
    let first = cache.get_or_compute(&scene, xplane(0.5));
    let second = cache.get_or_compute(&scene, xplane(0.5));
    assert!(
        Arc::ptr_eq(&first, &second),
        "unchanged inputs reuse the cache"
    );

    let mut moved = scene.clone();
    moved.meshes_mut()[0].transform = Affine3A::from_translation(Vec3::X);
    let third = cache.get_or_compute(&moved, xplane(0.5));
    assert!(!Arc::ptr_eq(&first, &third));

    let fourth = cache.get_or_compute(&scene, xplane(0.6));
    assert!(!Arc::ptr_eq(&third, &fourth));
}

#[test]
fn cache_reuses_across_material_only_change() {
    let scene = scene_with(cube());
    let mut cache = SectionCache::new();
    let first = cache.get_or_compute(&scene, xplane(0.5));
    let mut retinted = scene.clone();
    retinted.meshes_mut()[0].tint = [0.1, 0.2, 0.3, 1.0];
    let second = cache.get_or_compute(&retinted, xplane(0.5));
    assert!(Arc::ptr_eq(&first, &second), "material-only change reuses");
}

#[test]
fn hiding_a_layer_invalidates_the_cached_section() {
    let mut scene = scene_with(cube());
    let mut cache = SectionCache::new();
    let visible = cache.get_or_compute(&scene, xplane(0.5));
    assert_eq!(visible.per_layer.len(), 1);

    scene.meshes_mut()[0].visible = false;
    let hidden = cache.get_or_compute(&scene, xplane(0.5));
    assert!(
        !Arc::ptr_eq(&visible, &hidden),
        "visibility change invalidates the cache"
    );
    assert!(hidden.per_layer.is_empty());
}

#[test]
fn cache_invalidates_on_sculpted_vertices() {
    let scene = scene_with(cube());
    let mut cache = SectionCache::new();
    let first = cache.get_or_compute(&scene, xplane(0.5));

    // A sculpt keeps `topology_id` but mints a new `geometry_id`; the cache keys on the latter.
    let mut sculpted = scene.clone();
    let mesh = Arc::clone(&sculpted.meshes()[0].mesh);
    let mut vertices = mesh.vertices().to_vec();
    vertices[0].position[1] += 0.3;
    let new_mesh = mesh
        .with_sculpted_vertices(vertices)
        .expect("same vertex count");
    assert_eq!(new_mesh.topology_id(), mesh.topology_id());
    assert_ne!(new_mesh.geometry_id(), mesh.geometry_id());
    sculpted.meshes_mut()[0].mesh = Arc::new(new_mesh);

    let second = cache.get_or_compute(&sculpted, xplane(0.5));
    assert!(
        !Arc::ptr_eq(&first, &second),
        "sculpt commit invalidates the cache"
    );
    assert_ne!(
        first.per_layer[0].polylines, second.per_layer[0].polylines,
        "section contour changes after a sculpt"
    );
}

#[test]
fn far_affine_layer_contour_stays_on_the_world_plane() {
    // f64 pull-back keeps a far, rotated, non-uniformly scaled layer on the world plane.
    let scale = Vec3::new(3.0, 7.0, 2.0);
    let rot = Quat::from_axis_angle(Vec3::new(0.3, 0.8, 0.5).normalize(), 0.9);
    let trans = Vec3::new(1.0e6, -2.0e6, 3.0e6);
    let transform = Affine3A::from_scale_rotation_translation(scale, rot, trans);
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(cube()).with_transform(transform));

    let n = Vec3::new(0.4, 0.5, 0.768_221).normalize();
    let world_centroid = transform.transform_point3(Vec3::splat(0.5));
    let d = n.dot(world_centroid);
    let section = SceneSection::compute(&scene, SectionPlane::new(n, d).expect("unit normal"));
    assert_eq!(section.per_layer.len(), 1);
    let nd = n.as_dvec3();
    let dd = f64::from(d);
    let mut max_off = 0.0_f64;
    for line in &section.per_layer[0].polylines {
        assert!(!line.points.is_empty());
        for p in &line.points {
            max_off = max_off.max((nd.dot(*p) - dd).abs());
        }
    }
    assert!(
        max_off < 1.0e-3,
        "contour drifted {max_off} off the world plane (f32 cancellation)"
    );
}

#[test]
fn intersecting_section_keeps_a_local_offset_beyond_f32_range() {
    let source = cube();
    let mut vertices = source.vertices().to_vec();
    for vertex in &mut vertices {
        vertex.position = vertex.position.map(|lane| (0.8 + 0.15 * lane) * f32::MAX);
    }
    let mesh = Mesh::new(None, vertices, source.indices().to_vec()).expect("finite corners");
    let transform = Affine3A::from_scale_rotation_translation(
        Vec3::splat(1.0e-30),
        Quat::IDENTITY,
        Vec3::new(1.0e8, 2.0e8, -3.0e8),
    );
    let normal = Vec3::ONE.normalize();
    let center =
        to_daffine3(&transform).transform_point3(DVec3::splat(f64::from(f32::MAX) * 0.875));
    let plane =
        SectionPlane::new(normal, normal.dot(center.as_vec3())).expect("finite world plane");
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh).with_transform(transform));
    let result = SceneSection::compute(&scene, plane);
    assert_eq!(
        result.per_layer.len(),
        1,
        "the plane intersects the finite transformed cube"
    );
    assert!(result.per_layer[0].polylines.iter().any(|line| line.closed));
    for point in result.per_layer[0]
        .polylines
        .iter()
        .flat_map(|line| &line.points)
    {
        // One world-space unit of slack: the fixture coordinates sit near the f32 limit.
        assert!((normal.as_dvec3().dot(*point) - f64::from(plane.distance)).abs() < 1.0);
    }
}

#[test]
fn hidden_layers_contribute_no_contour() {
    let mut scene = scene_with(cube());
    scene.meshes_mut()[0].visible = false;
    let section = SceneSection::compute(&scene, xplane(0.5));
    assert!(section.per_layer.is_empty());
}

#[test]
fn cache_clear_forces_recomputation() {
    let scene = scene_with(cube());
    let mut cache = SectionCache::new();
    let first = cache.get_or_compute(&scene, xplane(0.5));
    cache.clear();
    let second = cache.get_or_compute(&scene, xplane(0.5));
    assert!(!Arc::ptr_eq(&first, &second));
    assert_eq!(*second, *first);
}

#[test]
fn non_finite_layer_transform_is_skipped() {
    let mut transform = Affine3A::IDENTITY;
    transform.matrix3.y_axis.y = f32::NAN;
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(cube()).with_transform(transform));
    let section = SceneSection::compute(&scene, xplane(0.5));
    assert!(section.per_layer.is_empty());
}

/// Which way the triangles behind a contour lie, by stepping off its first edge.
fn material_direction(line: &SectionPolyline, normal: DVec3) -> DVec3 {
    let left = normal.cross(line.points[1] - line.points[0]).normalize();
    match line.material.expect("consistent winding") {
        ContourSide::Left => left,
        ContourSide::Right => -left,
    }
}

#[test]
fn a_contour_names_the_side_behind_the_faces_under_any_transform() {
    // One triangle in the plane z = 0 facing +Z, so its material is toward -Z.
    let triangle = |indices: Vec<u32>| {
        let corners = [Vec3::ZERO, Vec3::X * 4.0, Vec3::Y * 4.0];
        Mesh::new(None, corners.map(Vertex::at).to_vec(), indices).expect("triangle")
    };
    let mirror = Affine3A::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    let turned = Affine3A::from_quat(Quat::from_rotation_y(std::f32::consts::PI));
    for (indices, transform, expected) in [
        (vec![0, 1, 2], Affine3A::IDENTITY, DVec3::NEG_Z),
        (vec![0, 2, 1], Affine3A::IDENTITY, DVec3::Z),
        (vec![0, 1, 2], mirror, DVec3::NEG_Z),
        (vec![0, 1, 2], turned, DVec3::Z),
    ] {
        let mut scene = Scene::new();
        scene.add(SceneMesh::new(triangle(indices)).with_transform(transform));
        for normal in [Vec3::Y, Vec3::NEG_Y] {
            for height in [1.0, 3.0] {
                let plane = SectionPlane::new(normal, height * normal.y).expect("plane");
                let section = SceneSection::compute(&scene, plane);
                let line = &section.per_layer[0].polylines[0];
                let found = material_direction(line, normal.as_dvec3());
                assert!((found - expected).length() < 1e-6, "{found} at {plane:?}");
            }
        }
    }
}
