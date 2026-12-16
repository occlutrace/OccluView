//! Tests for mesh-local ray picking and live-geometry queries.

use super::*;

#[test]
fn live_geometry_queries_reject_short_vertices_and_malformed_indices() {
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::Y),
        ],
        vec![0, 1, 2],
    )
    .expect("valid mesh");
    mesh.warm_bvh();
    let live = mesh.vertices().to_vec();
    let ray = Vec3::new(0.25, 0.25, 10.0);

    let hit = mesh
        .pick_ray_local_with_vertices(LiveRayPick::new(&live, &[], ray, -Vec3::Z), |_| true)
        .expect("the live triangle is hittable");
    assert_eq!(hit.0, 0);
    assert!(
        mesh.pick_ray_local_with_vertices(LiveRayPick::new(&[], &[], ray, -Vec3::Z), |_| true)
            .is_none()
    );
    assert!(
        mesh.pick_ray_local_with_vertices(
            LiveRayPick::new(&live, &[], ray, -Vec3::Z).with_indices(&[0, 1]),
            |_| true,
        )
        .is_none()
    );

    assert!(mesh.triangle_normal_local_with_vertices(&[], 0).is_none());
    assert!(
        mesh.triangle_normal_local_with_geometry(&live, &[0, 1], 0)
            .is_none()
    );
    assert!(
        mesh.triangle_normal_local_with_geometry(&live, &[0, 1, 7], 0)
            .is_none()
    );
    assert!(
        mesh.triangle_normal_local_with_geometry(&live, &[0, 1, 2], 1)
            .is_none()
    );
    let flat = vec![Vertex::at(Vec3::ZERO); 3];
    assert!(
        mesh.triangle_normal_local_with_geometry(&flat, &[0, 1, 2], 0)
            .is_none()
    );
}

#[test]
fn a_normal_stays_unit_for_large_finite_triangle_positions() {
    let large = 1.0e38_f32;
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::new(large, 0.0, 0.0)),
            Vertex::at(Vec3::new(0.0, large, 0.0)),
        ],
        vec![0, 1, 2],
    )
    .expect("valid mesh");
    let normal = mesh
        .triangle_normal_local_with_vertices(mesh.vertices(), 0)
        .expect("a finite non-collinear triangle has a normal");
    assert!((normal - Vec3::Z).length() < 1e-5, "normal {normal:?}");
}

#[test]
fn ray_picking_handles_large_and_small_finite_triangles() {
    for scale in [1.0e-20_f32, 1.0e-3_f32, 1.0e20_f32] {
        let mesh = Mesh::new(
            None,
            vec![
                Vertex::at(Vec3::ZERO),
                Vertex::at(Vec3::new(scale, 0.0, 0.0)),
                Vertex::at(Vec3::new(0.0, scale, 0.0)),
            ],
            vec![0, 1, 2],
        )
        .expect("valid triangle");
        let origin = Vec3::new(0.25 * scale, 0.25 * scale, scale);
        let (triangle, point) = mesh
            .pick_ray_local(origin, Vec3::NEG_Z, |_| true)
            .unwrap_or_else(|| panic!("scale {scale} triangle must be pickable"));
        assert_eq!(triangle, 0);
        assert!(
            (point - Vec3::new(0.25 * scale, 0.25 * scale, 0.0)).length() <= scale * 1.0e-4,
            "scale {scale} hit {point:?}"
        );
    }
}

#[test]
fn an_out_of_range_dirty_triangle_index_is_ignored() {
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::Y),
        ],
        vec![0, 1, 2],
    )
    .expect("valid mesh");
    mesh.warm_bvh();
    let live = mesh.vertices().to_vec();
    let hit = mesh.pick_ray_local_with_vertices(
        LiveRayPick::new(
            &live,
            &[usize::MAX / 3],
            Vec3::new(10.0, 10.0, 10.0),
            Vec3::X,
        ),
        |_| true,
    );
    assert!(hit.is_none(), "an out-of-range dirty index must be skipped");
}

/// Two unit right triangles, the second 1 mm above the first.
fn stacked_triangles() -> Mesh {
    let mut vertices = Vec::new();
    for z in [0.0, 1.0] {
        for position in [
            Vec3::new(0.0, 0.0, z),
            Vec3::new(1.0, 0.0, z),
            Vec3::new(0.0, 1.0, z),
        ] {
            vertices.push(Vertex::at(position));
        }
    }
    Mesh::new(None, vertices, vec![0, 1, 2, 3, 4, 5]).expect("valid mesh")
}

#[test]
fn the_nearest_of_two_hit_triangles_wins() {
    let mesh = stacked_triangles();
    let (triangle, point) = mesh
        .pick_ray_local(Vec3::new(0.25, 0.25, 10.0), -Vec3::Z, |_| true)
        .expect("both triangles are hit");
    assert_eq!(triangle, 1, "the upper triangle is nearer the ray origin");
    assert!((point.z - 1.0).abs() < 1e-5, "hit at {point:?}");
}

#[test]
fn an_unnormalized_direction_reports_the_same_hit() {
    let mesh = stacked_triangles();
    let (triangle, point) = mesh
        .pick_ray_local(Vec3::new(0.25, 0.25, 10.0), -Vec3::Z * 5.0, |_| true)
        .expect("both triangles are hit");
    assert_eq!(
        triangle, 1,
        "direction scale must not change the nearest hit"
    );
    assert!((point.z - 1.0).abs() < 1e-5, "hit at {point:?}");
}

#[test]
fn extreme_finite_directions_report_the_same_hit() {
    let mesh = stacked_triangles();
    mesh.warm_bvh();
    let live = mesh.vertices().to_vec();
    let origin = Vec3::new(0.25, 0.25, 10.0);
    for direction in [-Vec3::Z * f32::MAX, -Vec3::Z * f32::MIN_POSITIVE] {
        let (triangle, point) = mesh
            .pick_ray_local(origin, direction, |_| true)
            .expect("the direction has the same ray as -Z");
        assert_eq!(triangle, 1);
        assert!((point.z - 1.0).abs() < 1e-5, "hit at {point:?}");
        let live_hit = mesh
            .pick_ray_local_with_vertices(LiveRayPick::new(&live, &[], origin, direction), |_| true)
            .expect("live picking normalizes the same direction");
        assert_eq!(live_hit.0, 1);
        assert!((live_hit.1.z - 1.0).abs() < 1e-5, "hit at {:?}", live_hit.1);
    }
}

#[test]
fn an_out_of_range_dirty_triangle_does_not_hide_the_tree_hit() {
    let mesh = stacked_triangles();
    mesh.warm_bvh();
    let live = mesh.vertices().to_vec();
    let (triangle, point) = mesh
        .pick_ray_local_with_vertices(
            LiveRayPick::new(
                &live,
                &[usize::MAX / 3],
                Vec3::new(0.25, 0.25, 10.0),
                -Vec3::Z,
            ),
            |_| true,
        )
        .expect("the warm tree still hits the upper triangle");
    assert_eq!(
        triangle, 1,
        "an out-of-range dirty ordinal must not hide tree hits"
    );
    assert!((point.z - 1.0).abs() < 1e-5, "hit at {point:?}");
}
