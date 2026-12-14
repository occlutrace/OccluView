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
    assert!(mesh
        .pick_ray_local_with_vertices(LiveRayPick::new(&[], &[], ray, -Vec3::Z), |_| true)
        .is_none());
    assert!(mesh
        .pick_ray_local_with_vertices(
            LiveRayPick::new(&live, &[], ray, -Vec3::Z).with_indices(&[0, 1]),
            |_| true,
        )
        .is_none());

    assert!(mesh.triangle_normal_local_with_vertices(&[], 0).is_none());
    assert!(mesh
        .triangle_normal_local_with_geometry(&live, &[0, 1], 0)
        .is_none());
    assert!(mesh
        .triangle_normal_local_with_geometry(&live, &[0, 1, 7], 0)
        .is_none());
    assert!(mesh
        .triangle_normal_local_with_geometry(&live, &[0, 1, 2], 1)
        .is_none());
    let flat = vec![Vertex::at(Vec3::ZERO); 3];
    assert!(mesh
        .triangle_normal_local_with_geometry(&flat, &[0, 1, 2], 0)
        .is_none());
}
