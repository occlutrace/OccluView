use occluview_geometry::{COINCIDENT_POSITION_EPS_MM, coincident_position_key};

#[test]
fn a_crease_survives_a_group_past_the_threshold_on_the_edit_path() {
    let group = 400usize;
    let mut vertices = Vec::with_capacity(group * 3);
    let mut indices = Vec::with_capacity(group * 3);
    for i in 0..group {
        let facing_up = i % 2 == 0;
        let spread = i as f32 * 0.001;
        for corner in 0..3 {
            let mut vertex = super::EditVertex::at(if corner == 0 {
                [0.0, 0.0, 0.0]
            } else {
                [corner as f32, spread, 0.0]
            });
            if corner == 0 {
                vertex.normal = if facing_up {
                    [0.0, 1.0, 0.0]
                } else {
                    [1.0, 0.0, 0.0]
                };
            }
            indices.push(u32::try_from(vertices.len()).expect("index fits"));
            vertices.push(vertex);
        }
    }

    // Skip the recompute: it would overwrite these normals with the facets' own.
    super::smooth_duplicate_position_normals(&mut vertices);

    let shared: Vec<glam::Vec3> = vertices
        .iter()
        .filter(|vertex| vertex.position == [0.0, 0.0, 0.0])
        .map(|vertex| glam::Vec3::from_array(vertex.normal))
        .collect();
    assert_eq!(shared.len(), group);
    for normal in &shared {
        assert!(
            normal.dot(glam::Vec3::Y) > 0.99 || normal.dot(glam::Vec3::X) > 0.99,
            "a member of the crease came out at {normal:?}"
        );
    }
    assert!(shared.iter().any(|n| n.dot(glam::Vec3::Y) > 0.99));
    assert!(shared.iter().any(|n| n.dot(glam::Vec3::X) > 0.99));
}

#[test]
fn scaled_triangle_normals_contract_regression() {
    for scale in [1.0e-15_f32, 1.0, 1.0e20] {
        let mut vertices = [
            super::EditVertex::at([0.0, 0.0, 0.0]),
            super::EditVertex::at([0.0, scale, 0.0]),
            super::EditVertex::at([0.0, 0.0, scale]),
        ];
        super::recompute_all_normals(&mut vertices, &[0, 1, 2]).unwrap();
        for vertex in vertices {
            assert!(
                (glam::Vec3::from_array(vertex.normal) - glam::Vec3::X).length() < 1.0e-6,
                "healthy facets must keep their direction at scale {scale}"
            );
        }
    }
}

#[test]
fn one_tolerance_decides_which_vertices_share_a_normal() {
    let origin = [0.0_f32, 0.0, 0.0];
    let inside = [COINCIDENT_POSITION_EPS_MM * 0.4, 0.0, 0.0];
    let outside = [COINCIDENT_POSITION_EPS_MM * 4.0, 0.0, 0.0];

    assert_eq!(
        coincident_position_key(origin),
        coincident_position_key(inside),
        "positions inside the tolerance must be one point"
    );
    assert_ne!(
        coincident_position_key(origin),
        coincident_position_key(outside),
        "positions well outside it must not be"
    );
    assert_eq!(
        coincident_position_key([f32::NAN, f32::INFINITY, 0.0]),
        [0, 0, 0]
    );
}

#[test]
fn distant_vertices_keep_separate_normals_past_the_position_key_clamp() {
    let mut vertices = vec![
        crate::EditVertex::at([5_000_000.0, 0.0, 0.0]),
        crate::EditVertex::at([5_000_000.0, 1.0, 0.0]),
        crate::EditVertex::at([5_000_000.0, 0.0, 1.0]),
        crate::EditVertex::at([6_000_000.0, 0.0, 0.0]),
        crate::EditVertex::at([6_000_000.5, 1.0, 0.0]),
        crate::EditVertex::at([6_000_000.0, 0.0, 1.0]),
    ];

    super::recompute_all_normals(&mut vertices, &[0, 1, 2, 3, 4, 5]).unwrap();

    for vertex in &vertices[..3] {
        assert!(
            (glam::Vec3::from_array(vertex.normal) - glam::Vec3::X).length() < 1.0e-6,
            "far triangle A was blended: {:?}",
            vertex.normal
        );
    }
    let expected = glam::Vec3::new(1.0, -0.5, 0.0).normalize();
    for vertex in &vertices[3..] {
        assert!(
            (glam::Vec3::from_array(vertex.normal) - expected).length() < 1.0e-6,
            "far triangle B was blended: {:?}",
            vertex.normal
        );
    }
}
