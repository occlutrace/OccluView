use super::*;
use crate::repair::manifold::split_edges;

#[test]
fn nonmanifold_fin_is_split_to_border() {
    // Fin on an interior edge gives it three incident faces.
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
fn audit_mesh_edit_076_1_split_edges_keeps_two_largest_on_original_edge() {
    // Edge (0,1) has three faces with areas 0.5 (tri 0), 0.3 (tri 1), 0.2 (tri 2).
    // Edge (1,2) has three faces with areas 1.5 (tri 3), 1.0 (tri 4), 0.5 (tri 0).
    // The doc keeps the two largest on the original edge of each split, so the
    // original edge (0,1) must still carry tri 0 and tri 1 after both splits.
    let mut nonmanifold = mesh(
        vec![
            v([0.0, 0.0, 0.0]),
            v([1.0, 0.0, 0.0]),
            v([1.0, 1.0, 0.0]),
            v([0.0, 0.6, 0.0]),
            v([0.0, 0.4, 0.0]),
            v([4.0, 0.5, 0.0]),
            v([3.0, 0.5, 0.0]),
        ],
        vec![
            0, 1, 2, // area 0.5 on edge (0,1)
            0, 1, 3, // area 0.3 on edge (0,1)
            0, 1, 4, // area 0.2 on edge (0,1)
            1, 2, 5, // area 1.5 on edge (1,2)
            1, 2, 6, // area 1.0 on edge (1,2)
        ],
    );
    let mut report = crate::repair::RepairReport::default();
    split_edges(&mut nonmanifold, &mut report).expect("split non-manifold edges");
    assert_eq!(report.split_nonmanifold_edges, 2);

    let mut original_edge_faces = 0;
    for triangle in nonmanifold.indices.as_chunks::<3>().0 {
        let edges = [
            (triangle[0], triangle[1]),
            (triangle[1], triangle[2]),
            (triangle[2], triangle[0]),
        ];
        if edges.iter().any(|&(a, b)| (a.min(b), a.max(b)) == (0, 1)) {
            original_edge_faces += 1;
        }
    }
    assert_eq!(
        original_edge_faces, 2,
        "the two largest faces on original edge (0,1) must keep its endpoints"
    );
}
