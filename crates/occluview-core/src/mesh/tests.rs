use std::mem::size_of_val;

use glam::Vec3;

use super::*;

fn v(x: f32, y: f32, z: f32) -> Vertex {
    Vertex::at(Vec3::new(x, y, z))
}

#[test]
fn valid_mesh_constructs() {
    let mesh = Mesh::new(
        Some("tri".into()),
        vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
        vec![0, 1, 2],
    )
    .expect("valid mesh");
    assert_eq!(mesh.triangle_count(), 1);
    assert_eq!(mesh.name(), Some("tri"));
    assert!(!mesh.has_vertex_colors());
}

#[test]
fn default_vertex_matches_the_at_constructor() {
    assert_eq!(Vertex::default(), Vertex::at(Vec3::ZERO));
    assert_eq!(
        Vertex::default().color,
        [255, 255, 255, 255],
        "default must use the opaque white missing-color value"
    );
}

#[test]
fn mesh_memory_estimate_reserves_a_lazy_ray_pick_tree() {
    let mesh = Mesh::new(
        Some("tri".into()),
        vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
        vec![0, 1, 2],
    )
    .expect("valid mesh");
    let owned_geometry_bytes = size_of_val(mesh.vertices()) + size_of_val(mesh.indices());
    let cold_estimate = mesh.estimated_memory_bytes();
    assert!(
        cold_estimate > u64::try_from(owned_geometry_bytes).expect("geometry bytes"),
        "the cold scene estimate reserves the future BVH and its build bounds"
    );

    mesh.warm_bvh();

    assert!(
        mesh.estimated_memory_bytes() >= cold_estimate,
        "warming the tree does not move memory past the import reservation"
    );
}

#[test]
fn renderer_memory_estimate_covers_geometry_wireframe_and_texture_uploads() {
    let mut mesh = Mesh::new(
        Some("tri".into()),
        vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
        vec![0, 1, 2],
    )
    .expect("valid mesh");

    assert_eq!(mesh.estimated_gpu_memory_bytes(false), 144);
    assert_eq!(
        mesh.estimated_gpu_memory_bytes(true) - mesh.estimated_gpu_memory_bytes(false),
        32,
        "one triangle reserves the uploader's 32-byte wireframe index buffer"
    );

    mesh.set_texture(MeshTexture::new(3, 2, vec![128; 3 * 2 * 4]));
    assert_eq!(mesh.estimated_gpu_memory_bytes(false), 168);
    assert_eq!(mesh.estimated_gpu_memory_bytes(true), 200);
}

#[test]
fn a_live_vertex_pick_checks_triangles_that_left_the_original_bvh_bounds() {
    let mesh = Mesh::new(
        Some("tri".into()),
        vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
        vec![0, 1, 2],
    )
    .expect("valid mesh");
    mesh.warm_bvh();
    let live: Vec<Vertex> = mesh
        .vertices()
        .iter()
        .map(|vertex| Vertex::at(Vec3::from_array(vertex.position) + Vec3::new(0.0, 0.0, 5.0)))
        .collect();

    let hit = mesh
        .pick_ray_local_with_vertices(
            LiveRayPick::new(&live, &[0], Vec3::new(0.25, 0.25, 10.0), -Vec3::Z),
            |_| true,
        )
        .expect("dirty triangle should be picked at its live position");
    assert_eq!(hit.0, 0);
    assert!((hit.1.z - 5.0).abs() < 1e-5);
    assert_eq!(
        mesh.triangle_normal_local_with_vertices(&live, 0),
        Some(Vec3::Z)
    );
}

#[test]
fn a_huge_coincident_vertex_group_stays_linear() {
    let group = 20_000usize;
    let mut vertices = Vec::with_capacity(group * 3);
    let mut indices = Vec::with_capacity(group * 3);
    for i in 0..group {
        let angle = i as f32 * 0.0001;
        for corner in 0..3 {
            let mut vertex = Vertex::at(Vec3::ZERO);
            vertex.position = if corner == 0 {
                [0.0, 0.0, 0.0]
            } else {
                [corner as f32, i as f32 * 0.001, 0.0]
            };
            vertex.normal = [angle.cos(), angle.sin(), 0.0];
            indices.push(u32::try_from(vertices.len()).expect("index fits"));
            vertices.push(vertex);
        }
    }

    let started = std::time::Instant::now();
    let mesh = Mesh::new(Some("fan".into()), vertices, indices).expect("valid mesh");
    let elapsed = started.elapsed();

    assert_eq!(mesh.vertices().len(), group * 3);
    assert!(
        elapsed < std::time::Duration::from_millis(300),
        "coincident-group normal smoothing took {elapsed:?}; expected the linear path"
    );
    let shared = mesh
        .vertices()
        .iter()
        .filter(|vertex| vertex.position == [0.0, 0.0, 0.0])
        .count();
    assert_eq!(shared, group, "the fixture should share one position");
    for vertex in mesh.vertices() {
        let normal = Vec3::from_array(vertex.normal);
        assert!(
            normal.is_finite() && normal.length_squared() > 0.5,
            "a coherent group must still produce unit normals, got {normal:?}"
        );
    }
}

#[test]
fn triangle_mesh_computes_normals_when_source_has_none() {
    let mesh = Mesh::new(
        Some("tri".into()),
        vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
        vec![0, 1, 2],
    )
    .expect("valid mesh");

    for vertex in mesh.vertices() {
        assert_eq!(vertex.normal, [0.0, 0.0, 1.0]);
    }
}

#[test]
fn triangle_mesh_repairs_missing_normals_per_vertex() {
    let vertices = vec![
        v(0.0, 0.0, 0.0).with_normal(Vec3::Z),
        v(1.0, 0.0, 0.0),
        v(0.0, 1.0, 0.0).with_normal(Vec3::Z),
    ];

    let mesh = Mesh::new(Some("tri".into()), vertices, vec![0, 1, 2]).expect("valid mesh");

    for vertex in mesh.vertices() {
        assert_eq!(vertex.normal, [0.0, 0.0, 1.0]);
    }
}

#[test]
fn duplicate_position_normals_are_smoothed_for_soft_edges() {
    let soft_a = Vec3::new(0.0, 0.0, 1.0);
    let soft_b = Vec3::new(0.0, 0.20, 0.98).normalize();
    let vertices = vec![
        Vertex::at(Vec3::ZERO).with_normal(soft_a),
        Vertex::at(Vec3::X).with_normal(soft_a),
        Vertex::at(Vec3::Y).with_normal(soft_a),
        Vertex::at(Vec3::ZERO).with_normal(soft_b),
        Vertex::at(Vec3::Y).with_normal(soft_b),
        Vertex::at(Vec3::Z).with_normal(soft_b),
    ];

    let mesh =
        Mesh::new(Some("soft".into()), vertices, vec![0, 1, 2, 3, 4, 5]).expect("valid mesh");

    let expected = (soft_a + soft_b).normalize();
    assert_ne!(mesh.vertices()[0].normal, soft_a.to_array());
    assert_ne!(mesh.vertices()[3].normal, soft_b.to_array());
    assert!((Vec3::from_array(mesh.vertices()[0].normal) - expected).length() < 1e-5);
    assert!((Vec3::from_array(mesh.vertices()[3].normal) - expected).length() < 1e-5);
}

#[test]
fn near_duplicate_position_normals_are_smoothed_for_stl_float_noise() {
    let soft_a = Vec3::new(0.0, 0.0, 1.0);
    let soft_b = Vec3::new(0.0, 0.16, 0.987).normalize();
    let noisy_origin = Vec3::new(0.0007, -0.0006, 0.0003);
    let vertices = vec![
        Vertex::at(Vec3::ZERO).with_normal(soft_a),
        Vertex::at(Vec3::X).with_normal(soft_a),
        Vertex::at(Vec3::Y).with_normal(soft_a),
        Vertex::at(noisy_origin).with_normal(soft_b),
        Vertex::at(Vec3::Y).with_normal(soft_b),
        Vertex::at(Vec3::Z).with_normal(soft_b),
    ];

    let mesh =
        Mesh::new(Some("noisy".into()), vertices, vec![0, 1, 2, 3, 4, 5]).expect("valid mesh");

    let expected = (soft_a + soft_b).normalize();
    assert!((Vec3::from_array(mesh.vertices()[0].normal) - expected).length() < 1e-5);
    assert!((Vec3::from_array(mesh.vertices()[3].normal) - expected).length() < 1e-5);
}

#[test]
fn duplicate_position_normals_preserve_sharp_edges() {
    let vertices = vec![
        Vertex::at(Vec3::ZERO).with_normal(Vec3::X),
        Vertex::at(Vec3::Y).with_normal(Vec3::X),
        Vertex::at(Vec3::Z).with_normal(Vec3::X),
        Vertex::at(Vec3::ZERO).with_normal(Vec3::Y),
        Vertex::at(Vec3::X).with_normal(Vec3::Y),
        Vertex::at(Vec3::Z).with_normal(Vec3::Y),
    ];

    let mesh =
        Mesh::new(Some("sharp".into()), vertices, vec![0, 1, 2, 3, 4, 5]).expect("valid mesh");

    assert_eq!(mesh.vertices()[0].normal, Vec3::X.to_array());
    assert_eq!(mesh.vertices()[3].normal, Vec3::Y.to_array());
}

#[test]
fn bad_index_count_is_rejected() {
    let err = Mesh::new(None, vec![v(0.0, 0.0, 0.0)], vec![0, 1]).unwrap_err();
    assert!(matches!(
        err,
        CoreError::IndexCountNotMultipleOfThree { .. }
    ));
}

#[test]
fn out_of_range_index_is_rejected() {
    let err = Mesh::new(None, vec![v(0.0, 0.0, 0.0)], vec![0, 1, 5]).unwrap_err();
    assert!(matches!(err, CoreError::IndexOutOfRange { .. }));
}

#[test]
fn bbox_is_computed_and_cached() {
    let mesh = Mesh::new(
        None,
        vec![v(-1.0, -2.0, 0.0), v(3.0, 4.0, 0.0), v(0.0, 0.0, 0.0)],
        vec![0, 1, 2],
    )
    .expect("valid");
    let b = mesh.bbox();
    assert_eq!(b.min, Vec3::new(-1.0, -2.0, 0.0));
    assert_eq!(b.max, Vec3::new(3.0, 4.0, 0.0));
    assert_eq!(mesh.bbox(), b);
}

#[test]
fn vertex_color_is_detected() {
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO).with_color([10, 20, 30, 255]),
            v(1.0, 0.0, 0.0),
            v(0.0, 1.0, 0.0),
        ],
        vec![0, 1, 2],
    )
    .expect("valid");
    assert!(mesh.has_vertex_colors());
}

#[test]
fn builder_round_trip() {
    let mut b = MeshBuilder::new().with_name("built").reserve(3, 3);
    let a = b.push_vertex(v(0.0, 0.0, 0.0));
    let c = b.push_vertex(v(1.0, 0.0, 0.0));
    let d = b.push_vertex(v(0.0, 1.0, 0.0));
    b.push_triangle(a, c, d);
    let mesh = b.build().expect("valid");
    assert_eq!(mesh.name(), Some("built"));
    assert_eq!(mesh.triangle_count(), 1);
}

#[test]
fn vertex_uv_is_detected() {
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO).with_uv([0.0, 0.0]),
            Vertex::at(Vec3::new(1.0, 0.0, 0.0)).with_uv([1.0, 0.0]),
            Vertex::at(Vec3::new(0.0, 1.0, 0.0)).with_uv([0.0, 1.0]),
        ],
        vec![0, 1, 2],
    )
    .expect("valid");
    assert!(mesh.has_uvs());
}

#[test]
fn vertex_no_uv_is_not_detected() {
    let mesh = Mesh::new(
        None,
        vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
        vec![0, 1, 2],
    )
    .expect("valid");
    assert!(!mesh.has_uvs());
}

#[test]
fn set_texture_attaches() {
    let mut mesh = Mesh::new(
        None,
        vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
        vec![0, 1, 2],
    )
    .expect("valid");
    assert!(mesh.texture().is_none());
    mesh.set_texture(MeshTexture::white_1x1());
    assert!(mesh.texture().is_some());
}

#[test]
fn clearing_a_texture_mints_a_topology_id_only_when_one_was_attached() {
    let mut mesh = Mesh::new(
        None,
        vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
        vec![0, 1, 2],
    )
    .expect("valid");
    let before = mesh.topology_id();

    mesh.clear_texture();
    assert_eq!(mesh.topology_id(), before, "no texture to remove");

    mesh.set_texture(MeshTexture::white_1x1());
    assert!(mesh.texture().is_some());
    let attached = mesh.topology_id();
    assert_ne!(attached, before);

    mesh.clear_texture();
    assert!(mesh.texture().is_none());
    assert_ne!(mesh.topology_id(), attached);
}

#[test]
fn constructor_populates_read_only_bbox_cache() {
    let mesh = Mesh::new(
        None,
        vec![v(-1.0, -2.0, 0.0), v(3.0, 4.0, 0.0), v(0.0, 0.0, 0.0)],
        vec![0, 1, 2],
    )
    .expect("valid");

    assert!(mesh.bbox_is_cached(), "the constructor must fill the cache");
    assert_eq!(mesh.bbox(), mesh.bbox_uncached());
}

#[test]
fn topology_id_survives_clone_but_changes_for_new_mesh() {
    let mesh = Mesh::new(
        None,
        vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
        vec![0, 1, 2],
    )
    .expect("valid");
    let cloned = mesh.clone();
    let rebuilt = Mesh::new(
        None,
        vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
        vec![0, 1, 2],
    )
    .expect("valid");

    assert_eq!(mesh.topology_id(), cloned.topology_id());
    assert_ne!(mesh.topology_id(), rebuilt.topology_id());
}
