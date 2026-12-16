use super::*;

#[test]
fn point_clouds_are_rejected() {
    let cloud = MeshEditBuffers {
        vertices: vec![v([0.0, 0.0, 0.0])],
        indices: Vec::new(),
        topology: MeshTopology::PointCloud,
    };
    let err = repair_mesh(&cloud, RepairOptions::default()).expect_err("point cloud rejected");
    assert_eq!(err, MeshEditError::UnsupportedPointCloud);
}

#[test]
fn invalid_options_are_rejected() {
    let cube = cube();
    for options in [
        RepairOptions {
            weld_epsilon: 0.0,
            ..RepairOptions::default()
        },
        RepairOptions {
            weld_epsilon: f32::NAN,
            ..RepairOptions::default()
        },
        RepairOptions {
            tiny_hole_max_edges: 0,
            ..RepairOptions::default()
        },
        RepairOptions {
            debris_face_fraction: -0.1,
            ..RepairOptions::default()
        },
        RepairOptions {
            debris_diameter_fraction: f32::NAN,
            ..RepairOptions::default()
        },
        RepairOptions {
            weld_epsilon: f32::INFINITY,
            ..RepairOptions::default()
        },
        RepairOptions {
            debris_face_fraction: 1.1,
            ..RepairOptions::default()
        },
        RepairOptions {
            debris_diameter_fraction: 2.0,
            ..RepairOptions::default()
        },
    ] {
        let err = repair_mesh(&cube, options).expect_err("invalid options rejected");
        assert!(matches!(err, MeshEditError::InvalidOptions { .. }));
    }
}

#[test]
fn repair_rejects_nonfinite_positions_without_mutating_input() {
    for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for lane in 0..3 {
            let mut input = cube();
            input.vertices[0].position[lane] = invalid;
            let before = input.vertices[0].position.map(f32::to_bits);
            let result = repair_mesh(&input, RepairOptions::default());
            assert!(
                matches!(result, Err(MeshEditError::MalformedMesh { .. })),
                "invalid coordinate must be refused before welding: {result:?}"
            );
            assert_eq!(input.vertices[0].position.map(f32::to_bits), before);
            assert_eq!(input.indices, cube().indices);
        }
    }
}
