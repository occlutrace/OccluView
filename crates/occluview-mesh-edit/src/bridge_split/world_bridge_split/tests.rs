use super::*;

fn variant_name(error: &CoreBridgeSplitError) -> &'static str {
    match error {
        CoreBridgeSplitError::InvalidTransform { .. } => "InvalidTransform",
        CoreBridgeSplitError::Conversion { .. } => "Conversion",
        CoreBridgeSplitError::Kernel(_) => "Kernel",
        CoreBridgeSplitError::Core(_) => "Core",
        CoreBridgeSplitError::RobustCsg { .. } => "RobustCsg",
    }
}

#[test]
fn every_core_bridge_split_error_variant_renders_an_operator_message() {
    let cause = CoreError::Geometry("a triangle is degenerate".to_string());
    let variants = [
        CoreBridgeSplitError::InvalidTransform {
            reason: "the matrix is not invertible".to_string(),
        },
        CoreBridgeSplitError::Conversion {
            reason: "a coordinate is out of range".to_string(),
        },
        CoreBridgeSplitError::Kernel(BridgeSplitError::EmptyInput),
        CoreBridgeSplitError::Core(cause),
        CoreBridgeSplitError::RobustCsg {
            reason: "the fallback found no solid".to_string(),
        },
    ];
    for variant in &variants {
        assert!(!variant_name(variant).is_empty());
        let message = variant.to_string();
        assert!(!message.trim().is_empty(), "empty message for {variant:?}");
        assert!(
            !message.contains("occlu-") && !message.contains("occlu_"),
            "operator message names an internal crate: {message:?}"
        );
    }
}

#[cfg(feature = "robust-csg")]
#[test]
fn reflected_robust_split_keeps_local_winding() {
    let vertices = [
        [-1.0_f32, -1.0, -1.0],
        [1.0, -1.0, -1.0],
        [1.0, 1.0, -1.0],
        [-1.0, 1.0, -1.0],
        [-1.0, -1.0, 1.0],
        [1.0, -1.0, 1.0],
        [1.0, 1.0, 1.0],
        [-1.0, 1.0, 1.0],
    ]
    .into_iter()
    .map(|position| occluview_core::Vertex::at(position.into()))
    .collect();
    let indices = vec![
        0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7, 3,
        1, 2, 6, 1, 6, 5,
    ];
    let source = Mesh::new(Some("Cube".to_string()), vertices, indices).expect("cube");
    let signed_volume = |mesh: &Mesh| -> f64 {
        let vertices = mesh.vertices();
        let mut six_times_volume = 0.0_f64;
        for triangle in mesh.indices().as_chunks::<3>().0 {
            let [a, b, c] = [
                DVec3::from_array(vertices[triangle[0] as usize].position.map(f64::from)),
                DVec3::from_array(vertices[triangle[1] as usize].position.map(f64::from)),
                DVec3::from_array(vertices[triangle[2] as usize].position.map(f64::from)),
            ];
            six_times_volume += a.dot(b.cross(c));
        }
        six_times_volume / 6.0
    };
    assert!(
        (signed_volume(&source) - 8.0).abs() < 1.0e-9,
        "the fixture cube is outward with volume 8 mm3"
    );
    let transform = Affine3A::from_scale(Vec3::new(-1.5, 0.8, 1.2));
    let request = BridgeSplitRequest {
        center: Vec3::ZERO,
        normal: Vec3::X,
        kerf_mm: 0.05,
        disc_radius_mm: 60.0,
        max_disc_radius_mm: 60.0,
    };

    let result = bridge_split_mesh_in_world(&source, transform, request).expect("reflected split");
    for (label, part) in [("Part A", &result.part_a), ("Part B", &result.part_b)] {
        let volume = signed_volume(part);
        assert!(
            volume > 0.0,
            "{label} kept the reflected winding in local space: signed volume {volume}"
        );
    }
}

#[test]
fn a_prepared_source_measures_import_rims_in_world_mm() {
    let vertices = [
        [-0.1_f32, -0.1, -0.1],
        [0.1, -0.1, -0.1],
        [0.1, 0.1, -0.1],
        [-0.1, 0.1, -0.1],
        [-0.1, -0.1, 0.1],
        [0.1, -0.1, 0.1],
        [0.1, 0.1, 0.1],
        [-0.1, 0.1, 0.1],
    ]
    .into_iter()
    .map(|position| occluview_core::Vertex::at(position.into()))
    .collect();
    let mut indices = vec![
        0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7, 3,
        1, 2, 6, 1, 6, 5,
    ];
    // Removing one triangle leaves a rim of 0.2 + 0.2 + 0.2828 = 0.6828 mm at identity,
    // which is 6.828 mm under a x10 placement and must not be closed.
    indices.drain(..3);
    let source = Mesh::new(Some("Open cube".to_string()), vertices, indices).expect("open cube");
    let transform = Affine3A::from_scale(Vec3::splat(10.0));
    let request = BridgeSplitRequest {
        center: Vec3::ZERO,
        normal: Vec3::X,
        kerf_mm: 0.05,
        disc_radius_mm: 60.0,
        max_disc_radius_mm: 60.0,
    };

    let direct =
        bridge_split_mesh_in_world(&source, transform, request).expect("direct surface split");
    assert!(
        !direct.report.parts_closed,
        "the 6.828 mm world rim exceeds the 2 mm import limit"
    );

    let prepared =
        prepare_bridge_split_source(Arc::new(source), transform).expect("prepared source");
    let cached = bridge_split_prepared_mesh_in_world(&prepared, transform, request)
        .expect("cached surface split");
    assert!(
        !cached.report.parts_closed,
        "a cached source must measure the same 6.828 mm world rim through the placement"
    );
}
