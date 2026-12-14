use super::*;

/// Two triangles with one bit-identical corner pair and one corner pair 2.5e-5 apart.
fn near_weld_fixture() -> MeshEditBuffers {
    mesh(
        vec![
            v([0.0, 0.0, 0.0]),
            v([1.0, 0.0, 0.0]),
            v([0.0, 1.0, 0.0]),
            v([2.5e-5, 0.0, 0.0]),
            v([1.0, 0.0, 0.0]),
            v([0.0, -1.0, 0.0]),
        ],
        vec![0, 1, 2, 3, 5, 4],
    )
}

#[test]
fn stl_soup_cube_welds_watertight() {
    let result = repair(&soup(&cube()));
    assert_eq!(result.report.welded_vertices, 28);
    assert_eq!(result.mesh.vertices.len(), 8);
    assert_eq!(result.mesh.triangle_count(), 12);
    assert_eq!(one_face_edge_count(&result.mesh), 0);
    assert!(signed_volume(&result.mesh) > 0.0);
    assert!(result.report.warnings.is_empty());
}

#[test]
fn same_positions_different_colors_are_not_welded() {
    let mut soup_mesh = soup(&mesh(
        vec![v([0.0, 0.0, 0.0]), v([1.0, 0.0, 0.0]), v([0.0, 1.0, 0.0])],
        vec![0, 1, 2, 0, 1, 2],
    ));
    for vertex in &mut soup_mesh.vertices[..3] {
        vertex.color = [200, 10, 10, 255];
    }
    for vertex in &mut soup_mesh.vertices[3..] {
        vertex.color = [10, 10, 200, 255];
    }
    let result = repair(&soup_mesh);
    assert_eq!(result.report.welded_vertices, 0);
    assert_eq!(result.report.output_vertices, 6);
}

#[test]
fn repair_weld_preserves_healthy_tetrahedra_at_tiny_scales() {
    for scale in [1.0e-30_f32, 1.0e-20, 1.0e-10, 1.0] {
        let source = MeshEditBuffers {
            vertices: [
                [0.0, 0.0, 0.0],
                [scale, 0.0, 0.0],
                [0.0, scale, 0.0],
                [0.0, 0.0, scale],
            ]
            .map(EditVertex::at)
            .to_vec(),
            indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
            topology: MeshTopology::TriangleMesh,
        };
        let result = repair_mesh(&source, RepairOptions::default()).unwrap();
        assert_eq!(
            result.mesh, source,
            "healthy tetrahedron must survive repair at scale {scale}"
        );
        assert!(!result.report.changed_content());
    }
}

#[test]
fn vertices_within_the_weld_epsilon_merge() {
    let result = repair(&near_weld_fixture());
    assert_eq!(
        result.report.welded_vertices, 2,
        "each near pair merges once"
    );
}

#[test]
fn exact_weld_only_merges_only_bit_identical_positions() {
    let result = repair_mesh(
        &near_weld_fixture(),
        RepairOptions {
            exact_weld_only: true,
            ..RepairOptions::default()
        },
    )
    .unwrap();
    assert_eq!(
        result.report.welded_vertices, 1,
        "only the bit-identical pair merges"
    );
}
