use super::*;

#[test]
fn stl_soup_cube_welds_watertight() {
    let result = repair(&soup(&cube()));
    assert_eq!(result.report.welded_vertices, 28);
    assert_eq!(result.mesh.vertices.len(), 8);
    assert_eq!(result.mesh.triangle_count(), 12);
    assert_eq!(boundary_edge_count(&result.mesh), 0);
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
fn degenerate_triangles_are_removed_with_exact_counts() {
    let mut broken = cube();
    broken.vertices.push(v([2.0, 0.0, 0.0]));
    broken.indices.extend_from_slice(&[0, 1, 8]); // exactly collinear sliver
    broken.indices.extend_from_slice(&[0, 0, 1]); // repeated index
    let result = repair(&broken);
    assert_eq!(result.report.removed_degenerate_triangles, 2);
    assert_eq!(result.report.removed_unreferenced_vertices, 1);
    assert_eq!(result.mesh.triangle_count(), 12);
    assert_eq!(boundary_edge_count(&result.mesh), 0);
}

#[test]
fn duplicate_faces_same_and_opposite_winding_are_removed() {
    let mut doubled = cube();
    doubled.indices.extend_from_slice(&[4, 5, 6]); // same winding
    doubled.indices.extend_from_slice(&[4, 6, 5]); // opposite winding
    let result = repair(&doubled);
    assert_eq!(result.report.removed_duplicate_triangles, 2);
    assert_eq!(result.mesh.triangle_count(), 12);
    assert!(signed_volume(&result.mesh) > 0.0);
}

#[test]
fn nonmanifold_fin_is_split_to_border() {
    // A small fin triangle glued onto an interior grid edge: that edge gets
    // three incident faces. The two larger grid faces must keep the original
    // edge; the fin is re-pointed onto duplicated vertices.
    let mut finned = grid(10);
    let apex = finned.vertices.len() as u32;
    finned.vertices.push(v([0.55, 0.45, 0.1]));
    finned.indices.extend_from_slice(&[0, 11, apex]);
    let result = repair(&finned);
    assert_eq!(result.report.split_nonmanifold_edges, 1);
    assert!(max_edge_face_count(&result.mesh) <= 2);
    assert!(result.report.output_vertices > result.report.input_vertices);
}

#[test]
fn bowtie_vertex_is_split_into_separable_fans() {
    let bowtie = mesh(
        vec![
            v([0.0, 0.0, 0.0]),
            v([1.0, 0.0, 0.0]),
            v([0.0, 1.0, 0.0]),
            v([-1.0, 0.0, 0.0]),
            v([0.0, -1.0, 0.0]),
        ],
        vec![0, 1, 2, 0, 3, 4],
    );
    let result = repair(&bowtie);
    assert_eq!(result.report.split_bowtie_vertices, 1);
    assert_eq!(component_count(&result.mesh), 2);
    assert!(result.report.output_vertices > result.report.input_vertices);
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
