//! Hole-filling tests: pinched rims, selection gating, mm perimeter cap.

use crate::tests::open_edge_count;
use crate::{
    EditVertex, FaceSelection, MeshEditBuffers, MeshEditOptions, MeshTopology, fill_holes,
    fill_selected_holes,
};

fn tri_mesh(vertices: Vec<EditVertex>, indices: Vec<u32>) -> MeshEditBuffers {
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

fn two_bowls_sharing_a_pinch_vertex() -> MeshEditBuffers {
    let vertices = vec![
        EditVertex::at([0.0, 0.0, 0.0]), // shared pinch vertex
        EditVertex::at([-1.0, 0.0, 0.0]),
        EditVertex::at([-1.0, 1.0, 0.0]),
        EditVertex::at([0.0, 1.0, 0.0]),
        EditVertex::at([-0.5, 0.5, 1.0]),
        EditVertex::at([0.0, -1.0, 0.0]),
        EditVertex::at([1.0, -1.0, 0.0]),
        EditVertex::at([1.0, 0.0, 0.0]),
        EditVertex::at([0.5, -0.5, 1.0]),
    ];
    let indices = vec![
        4, 0, 1, 4, 1, 2, 4, 2, 3, 4, 3, 0, // bowl A
        8, 0, 5, 8, 5, 6, 8, 6, 7, 8, 7, 0, // bowl B
    ];
    tri_mesh(vertices, indices)
}

/// Flat fan: apex over a `rim_len`-gon rim; triangle `i` owns rim edge `i`.
fn fan_mesh(rim_len: usize, radius: f32) -> MeshEditBuffers {
    let mut vertices = vec![EditVertex::at([0.0, 0.0, 0.0])];
    for index in 0..rim_len {
        let theta = std::f32::consts::TAU * (index as f32) / (rim_len as f32);
        vertices.push(EditVertex::at([
            radius * theta.cos(),
            radius * theta.sin(),
            0.0,
        ]));
    }
    let mut indices = Vec::new();
    for index in 0..rim_len {
        let a = 1 + index as u32;
        let b = 1 + ((index + 1) % rim_len) as u32;
        indices.extend_from_slice(&[0, a, b]);
    }
    tri_mesh(vertices, indices)
}

fn first_n_selected(face_count: usize, count: usize) -> FaceSelection {
    FaceSelection::new((0..face_count).map(|index| index < count).collect())
}

#[test]
fn adjacent_pinched_rims_both_close() {
    let mesh = two_bowls_sharing_a_pinch_vertex();

    let split =
        crate::topology::pinch::split_boundary_pinch_vertices(&mesh, None).expect("pinch split");
    let (_, split_count) = split.expect("one pinch vertex split");
    assert_eq!(split_count, 1);

    let options = MeshEditOptions {
        protect_scan_border: false,
        ..MeshEditOptions::default()
    };
    let result = fill_holes(&mesh, None, options).expect("close adjacent holes");
    assert_eq!(result.report.filled_holes, 2);
    assert!(result.report.warnings.is_empty());
    assert_eq!(open_edge_count(&result.mesh), 0);
}

#[test]
fn lasso_majority_selection_closes_a_large_rim() {
    let mesh = fan_mesh(64, 1.0);
    let tight = MeshEditOptions {
        max_boundary_loop: 10,
        protect_scan_border: false,
        ..MeshEditOptions::default()
    };

    let unselected = fill_holes(&mesh, None, tight).expect("unselected large rim");
    assert_eq!(unselected.report.filled_holes, 0);
    assert_eq!(unselected.report.warnings.len(), 1);
    assert_eq!(
        unselected.report.skipped_oversize_rims, 1,
        "the unselected rim exceeds max_boundary_loop"
    );

    // A selection raises the edge cap to `CLOSE_HOLES_EDGE_CEILING`, above this rim.
    let selection = first_n_selected(64, 64);
    let selected = fill_holes(&mesh, Some(&selection), tight).expect("selected large rim");
    assert_eq!(selected.report.filled_holes, 1);
    assert_eq!(open_edge_count(&selected.mesh), 0);
}

#[test]
fn selection_qualifies_on_majority_rim_coverage() {
    let mesh = fan_mesh(16, 1.0);

    let majority = first_n_selected(16, 9);
    let closed = fill_selected_holes(&mesh, &majority, MeshEditOptions::default())
        .expect("majority selection");
    assert_eq!(closed.report.filled_holes, 1);

    let minority = first_n_selected(16, 7);
    let open = fill_selected_holes(&mesh, &minority, MeshEditOptions::default())
        .expect("minority selection");
    assert_eq!(open.report.filled_holes, 0);
    assert!(open.report.warnings.is_empty());
}

#[test]
fn mm_perimeter_cap_gates_the_unselected_button() {
    let within = fan_mesh(16, 2.0);
    let over = fan_mesh(16, 3.0);
    let capped = MeshEditOptions {
        max_rim_perimeter_mm: Some(15.0),
        protect_scan_border: false,
        ..MeshEditOptions::default()
    };

    let closed = fill_holes(&within, None, capped).expect("within mm cap");
    assert_eq!(closed.report.filled_holes, 1);

    let skipped = fill_holes(&over, None, capped).expect("over mm cap");
    assert_eq!(skipped.report.filled_holes, 0);
    assert_eq!(skipped.report.skipped_oversize_rims, 1);
    assert_eq!(skipped.report.warnings.len(), 1);
}

#[test]
fn selection_respects_the_mm_perimeter_cap_when_enabled() {
    let mesh = fan_mesh(16, 1.0);
    let tiny_cap = MeshEditOptions {
        max_rim_perimeter_mm: Some(5.0),
        protect_scan_border: false,
        ..MeshEditOptions::default()
    };

    let button = fill_holes(&mesh, None, tiny_cap).expect("button over mm cap");
    assert_eq!(button.report.filled_holes, 0);
    assert_eq!(button.report.skipped_oversize_rims, 1);

    let selection = first_n_selected(16, 16);
    let lasso = fill_holes(&mesh, Some(&selection), tiny_cap).expect("selected rim exceeds mm cap");
    assert_eq!(lasso.report.filled_holes, 0);
    assert_eq!(lasso.report.skipped_oversize_rims, 1);
    assert_eq!(lasso.mesh.indices, mesh.indices);
    let unlimited = fill_holes(&mesh, Some(&selection), MeshEditOptions::default())
        .expect("selection with the perimeter limit off");
    assert_eq!(unlimited.report.filled_holes, 1);
}

#[test]
fn default_options_leave_mm_gating_off() {
    let mesh = fan_mesh(16, 3.0);
    assert_eq!(MeshEditOptions::default().max_rim_perimeter_mm, None);
    let options = MeshEditOptions {
        protect_scan_border: false,
        ..MeshEditOptions::default()
    };
    let result = fill_holes(&mesh, None, options).expect("no mm cap");
    assert_eq!(result.report.filled_holes, 1);
    assert_eq!(open_edge_count(&result.mesh), 0);
}

#[test]
fn lone_triangle_rim_is_never_capped_with_its_reverse_twin() {
    let vertices = vec![
        EditVertex::at([0.0, 0.0, 0.0]),
        EditVertex::at([1.0, 0.0, 0.0]),
        EditVertex::at([0.0, 1.0, 0.0]),
    ];
    let mesh = tri_mesh(vertices, vec![0, 1, 2]);
    let options = MeshEditOptions {
        protect_scan_border: false,
        ..MeshEditOptions::default()
    };
    let result = fill_holes(&mesh, None, options).expect("fill runs on a lone triangle");
    assert_eq!(
        result.report.skipped_damaged_rims, 1,
        "the rim reaches the capper and is refused"
    );
    assert_eq!(
        result.report.filled_holes, 0,
        "the reverse-twin cap must be refused"
    );
    assert_eq!(
        result.mesh.indices.len(),
        3,
        "no duplicate face may be emitted"
    );
}
