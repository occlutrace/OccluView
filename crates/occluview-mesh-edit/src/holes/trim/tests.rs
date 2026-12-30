use crate::tests::open_edge_count;
use crate::{
    EditVertex, FaceSelection, MeshEditBuffers, MeshEditOptions, MeshTopology, fill_selected_holes,
};

#[test]
fn audit_mesh_edit_074_1_nested_loose_piece_goes_with_the_cap() {
    // A marked, flat 8-triangle frame A sits inside the hole. Its outer rim
    // comes first and its rim box encloses the unmarked 2-triangle flake B;
    // A itself is then assigned as debris of the outer hole rim.
    let mut vertices = vec![
        EditVertex::at([12.0, 12.0, 0.0]),
        EditVertex::at([18.0, 12.0, 0.0]),
        EditVertex::at([18.0, 18.0, 0.0]),
        EditVertex::at([12.0, 18.0, 0.0]),
        EditVertex::at([14.0, 14.0, 0.0]),
        EditVertex::at([16.0, 14.0, 0.0]),
        EditVertex::at([16.0, 16.0, 0.0]),
        EditVertex::at([14.0, 16.0, 0.0]),
        EditVertex::at([14.5, 14.5, 0.0]),
        EditVertex::at([15.5, 14.5, 0.0]),
        EditVertex::at([15.5, 15.5, 0.0]),
        EditVertex::at([14.5, 15.5, 0.0]),
    ];
    let mut indices = vec![
        // Frame A: four quads around the inner square (marked).
        0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7,
        // Flake B inside A's inner square (unmarked).
        8, 9, 10, 8, 10, 11,
    ];
    let mut mark = vec![true; 8];
    mark.extend_from_slice(&[false, false]);

    let base = u32::try_from(vertices.len()).expect("small fixture");
    for j in 0..=30_u32 {
        for i in 0..=30_u32 {
            vertices.push(EditVertex::at([i as f32, j as f32, 0.0]));
        }
    }
    let at = |i: u32, j: u32| base + j * 31 + i;
    for j in 0..30_u32 {
        for i in 0..30_u32 {
            if (10..20).contains(&i) && (10..20).contains(&j) {
                continue;
            }
            indices.extend_from_slice(&[at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            indices.extend_from_slice(&[at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
            let marked = (6..=23).contains(&i) && (6..=23).contains(&j);
            mark.extend_from_slice(&[marked, marked]);
        }
    }
    let mesh = MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    };
    assert_eq!(mark.len(), mesh.triangle_count());

    let result = fill_selected_holes(
        &mesh,
        &FaceSelection::new(mark),
        MeshEditOptions {
            compact_vertices: true,
            heal_boundary_rims: true,
            ..MeshEditOptions::default()
        },
    )
    .expect("fill runs");

    assert_eq!(result.report.filled_holes, 1, "the marked hole closes");
    assert_eq!(result.report.skipped_damaged_rims, 0);
    assert_eq!(
        result.report.removed_triangles, 10,
        "the 8-triangle frame and the 2-triangle flake inside its rim box both go with the cap"
    );
    assert_eq!(
        open_edge_count(&result.mesh),
        4 * 30,
        "only the sheet border stays open"
    );
}
