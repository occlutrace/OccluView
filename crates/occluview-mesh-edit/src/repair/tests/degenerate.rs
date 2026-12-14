use super::*;

#[test]
fn degenerate_triangles_are_removed_with_exact_counts() {
    let mut broken = cube();
    broken.vertices.push(v([2.0, 0.0, 0.0]));
    broken.indices.extend_from_slice(&[0, 1, 8]); // collinear
    broken.indices.extend_from_slice(&[0, 0, 1]);
    let result = repair(&broken);
    assert_eq!(result.report.removed_degenerate_triangles, 2);
    assert_eq!(result.report.removed_unreferenced_vertices, 1);
    assert_eq!(result.mesh.triangle_count(), 12);
    assert_eq!(one_face_edge_count(&result.mesh), 0);
}

#[test]
fn height_ratio_removes_only_triangles_below_the_threshold() {
    let two_triangles = mesh(
        vec![
            v([0.0, 0.0, 0.0]),
            v([1.0, 0.0, 0.0]),
            v([0.5, 1.0e-6, 0.0]),
            v([2.0, 0.0, 0.0]),
            v([3.0, 0.0, 0.0]),
            v([2.5, 1.0e-4, 0.0]),
        ],
        vec![0, 1, 2, 3, 4, 5],
    );
    let options = RepairOptions {
        tiny_hole_max_edges: 1,
        ..RepairOptions::default()
    };
    let result = repair_mesh(&two_triangles, options).expect("repair succeeds");
    assert_eq!(
        result.report.removed_degenerate_triangles,
        1,
        "height 1e-6 of the longest edge is degenerate"
    );
    assert_eq!(result.mesh.triangle_count(), 1, "height 1e-4 stays");
}

#[test]
fn duplicate_faces_same_and_opposite_winding_are_removed() {
    let mut doubled = cube();
    doubled.indices.extend_from_slice(&[4, 5, 6]);
    doubled.indices.extend_from_slice(&[4, 6, 5]);
    let result = repair(&doubled);
    assert_eq!(result.report.removed_duplicate_triangles, 2);
    assert_eq!(result.mesh.triangle_count(), 12);
    assert!(signed_volume(&result.mesh) > 0.0);
}
