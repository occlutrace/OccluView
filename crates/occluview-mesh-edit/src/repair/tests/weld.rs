use super::*;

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
        let source = mesh(
            [
                [0.0, 0.0, 0.0],
                [scale, 0.0, 0.0],
                [0.0, scale, 0.0],
                [0.0, 0.0, scale],
            ]
            .map(EditVertex::at)
            .to_vec(),
            vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
        );
        let result = repair_mesh(&source, RepairOptions::default()).unwrap();
        assert_eq!(
            result.mesh, source,
            "healthy tetrahedron must survive repair at scale {scale}"
        );
        assert!(!result.report.changed_content());
    }
}

#[test]
fn exact_weld_merges_positions_that_differ_only_by_signed_zero() {
    let mut soup_mesh = soup(&cube());
    for (index, vertex) in soup_mesh.vertices.iter_mut().enumerate() {
        if vertex.position[0] == 0.0 && index % 2 == 0 {
            vertex.position[0] = -0.0;
        }
    }
    let options = RepairOptions {
        exact_weld_only: true,
        ..RepairOptions::default()
    };
    let result = repair_mesh(&soup_mesh, options).expect("repair succeeds");
    assert_eq!(result.report.welded_vertices, 28);
    assert_eq!(result.mesh.vertices.len(), 8);
    assert_eq!(one_face_edge_count(&result.mesh), 0);
}
