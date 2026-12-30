//! Tests for separator disc splitting of prepared solids.

use std::ops::Range;

use manifold_csg::Manifold;

use super::*;

mod remote_and_limits;

fn append_box(mesh: &mut RobustMesh, min: [f64; 3], max: [f64; 3]) -> Range<usize> {
    let base = mesh.positions.len() as u64;
    let index_start = mesh.indices.len();
    mesh.positions.extend([
        [min[0], min[1], min[2]],
        [max[0], min[1], min[2]],
        [max[0], max[1], min[2]],
        [min[0], max[1], min[2]],
        [min[0], min[1], max[2]],
        [max[0], min[1], max[2]],
        [max[0], max[1], max[2]],
        [min[0], max[1], max[2]],
    ]);
    mesh.indices.extend([
        base,
        base + 2,
        base + 1,
        base,
        base + 3,
        base + 2,
        base + 4,
        base + 5,
        base + 6,
        base + 4,
        base + 6,
        base + 7,
        base,
        base + 1,
        base + 5,
        base,
        base + 5,
        base + 4,
        base + 3,
        base + 7,
        base + 6,
        base + 3,
        base + 6,
        base + 2,
        base,
        base + 4,
        base + 7,
        base,
        base + 7,
        base + 3,
        base + 1,
        base + 2,
        base + 6,
        base + 1,
        base + 6,
        base + 5,
    ]);
    index_start..mesh.indices.len()
}

fn empty_mesh() -> RobustMesh {
    RobustMesh {
        positions: Vec::new(),
        indices: Vec::new(),
    }
}

fn reverse_faces(mesh: &mut RobustMesh, indices: Range<usize>) {
    for triangle in mesh.indices[indices].as_chunks_mut::<3>().0 {
        triangle.swap(1, 2);
    }
}

fn split_gap(split: &RobustSplit, center: [f64; 3], normal: [f64; 3]) -> f64 {
    let center = DVec3::from_array(center);
    let normal = DVec3::from_array(normal).normalize();
    let positive_min = split
        .part_a
        .positions
        .iter()
        .map(|&position| (DVec3::from_array(position) - center).dot(normal))
        .fold(f64::INFINITY, f64::min);
    let negative_max = split
        .part_b
        .positions
        .iter()
        .map(|&position| (DVec3::from_array(position) - center).dot(normal))
        .fold(f64::NEG_INFINITY, f64::max);
    positive_min - negative_max
}

fn bridge_disc() -> SeparatorDisc {
    SeparatorDisc {
        center: [0.0, 0.0, 0.0],
        normal: [1.0, 0.0, 0.0],
        kerf_mm: 0.2,
        radius_mm: 3.0,
    }
}

fn cube_with_microscopic_component() -> RobustMesh {
    let mut mesh = empty_mesh();
    append_box(&mut mesh, [-2.0, -1.0, -1.0], [2.0, 1.0, 1.0]);
    append_box(
        &mut mesh,
        [3.0, 0.0, 0.0],
        [3.0 + 2.0e-12, 2.0e-12, 2.0e-12],
    );
    mesh
}

#[test]
fn overlapping_closed_shells_are_split_as_one_additive_solid() {
    let mut mesh = empty_mesh();
    append_box(&mut mesh, [-2.0, -1.0, -1.0], [1.0, 1.0, 1.0]);
    append_box(&mut mesh, [-1.0, -1.0, -1.0], [2.0, 1.0, 1.0]);

    let result = split_with_separator_disc(&mesh, bridge_disc()).expect("overlapping shells split");
    assert_eq!(result.report.part_a_physical_components, 1);
    assert_eq!(result.report.part_b_physical_components, 1);
}

#[test]
fn three_physical_results_are_composed_into_two_logical_sides() {
    let mut mesh = empty_mesh();
    append_box(&mut mesh, [-2.0, -1.0, -1.0], [2.0, 1.0, 1.0]);
    append_box(&mut mesh, [3.0, -0.2, -0.2], [3.1, 0.2, 0.2]);

    let result = split_with_separator_disc(&mesh, bridge_disc());

    let result = result.expect("logical split");
    assert_eq!(result.report.part_a_physical_components, 2);
    assert_eq!(result.report.part_b_physical_components, 1);
    assert!(result.report.part_a_cut_loops >= 1);
    assert!(result.report.part_b_cut_loops >= 1);
}

#[test]
fn prepared_solid_is_thread_safe_and_reused_without_mutating_source() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<PreparedRobustSolid>();

    let mut mesh = empty_mesh();
    append_box(&mut mesh, [-2.0, -1.0, -1.0], [2.0, 1.0, 1.0]);
    let original = mesh.clone();
    let prepared = prepare_robust_solid(&mesh).expect("prepared");
    let first = prepared
        .split_with_separator_disc(&identity_transform(), bridge_disc())
        .expect("first split");
    let second = prepared
        .split_with_separator_disc(&identity_transform(), bridge_disc())
        .expect("second split");

    assert_eq!(first, second);
    assert_eq!(mesh, original);
}

#[test]
fn nested_inward_shell_preserves_a_real_cavity() {
    let mut mesh = empty_mesh();
    append_box(&mut mesh, [-2.0; 3], [2.0; 3]);
    let cavity = append_box(&mut mesh, [-1.0; 3], [1.0; 3]);
    reverse_faces(&mut mesh, cavity);

    let prepared = prepare_robust_solid(&mesh).expect("nested cavity");

    assert!((prepared.local_volume() - 56.0).abs() < 1.0e-8);
}

#[test]
fn globally_reversed_hollow_solid_preserves_its_cavity() {
    let mut mesh = empty_mesh();
    let outer = append_box(&mut mesh, [-2.0; 3], [2.0; 3]);
    let cavity = append_box(&mut mesh, [-1.0; 3], [1.0; 3]);
    reverse_faces(&mut mesh, cavity.clone());
    reverse_faces(&mut mesh, outer);
    reverse_faces(&mut mesh, cavity);

    let prepared = prepare_robust_solid(&mesh).expect("globally reversed hollow solid");

    assert!((prepared.local_volume() - 56.0).abs() < 1.0e-8);
}

#[test]
fn cavity_may_span_the_union_of_overlapping_additive_shells() {
    let mut mesh = empty_mesh();
    append_box(&mut mesh, [-2.0, -1.0, -1.0], [0.5, 1.0, 1.0]);
    append_box(&mut mesh, [-0.5, -1.0, -1.0], [2.0, 1.0, 1.0]);
    let cavity = append_box(&mut mesh, [-1.0, -0.5, -0.5], [1.0, 0.5, 0.5]);
    reverse_faces(&mut mesh, cavity);

    let prepared = prepare_robust_solid(&mesh).expect("cavity inside additive union");

    assert!((prepared.local_volume() - 14.0).abs() < 1.0e-8);
}

#[test]
fn hollow_shell_split_keeps_both_inner_and_outer_cut_rims() {
    let mut mesh = empty_mesh();
    append_box(&mut mesh, [-2.0; 3], [2.0; 3]);
    let cavity = append_box(&mut mesh, [-1.0; 3], [1.0; 3]);
    reverse_faces(&mut mesh, cavity);

    let split = split_with_separator_disc(&mesh, bridge_disc()).expect("hollow shell split");

    assert_eq!(split.report.part_a_cut_loops, 2);
    assert_eq!(split.report.part_b_cut_loops, 2);
    assert!((split_gap(&split, bridge_disc().center, bridge_disc().normal) - 0.2).abs() < 1.0e-8);
}

#[test]
fn globally_reversed_input_is_reoriented_as_one_model() {
    let mut mesh = empty_mesh();
    let faces = append_box(&mut mesh, [-1.0; 3], [1.0; 3]);
    reverse_faces(&mut mesh, faces);

    let prepared = prepare_robust_solid(&mesh).expect("globally reversed solid");

    assert!((prepared.local_volume() - 8.0).abs() < 1.0e-8);
}

#[test]
fn uncontained_mixed_winding_is_rejected_deterministically() {
    let mut mesh = empty_mesh();
    append_box(&mut mesh, [-1.0; 3], [1.0; 3]);
    let reversed = append_box(&mut mesh, [3.0, -1.0, -1.0], [5.0, 1.0, 1.0]);
    reverse_faces(&mut mesh, reversed);

    let first = prepare_robust_solid(&mesh).expect_err("uncontained inward shell");
    let second = prepare_robust_solid(&mesh).expect_err("deterministic refusal");

    assert_eq!(first, second);
    assert!(matches!(
        first,
        RobustCsgError::AmbiguousShellWinding { .. }
    ));
}

#[test]
fn separately_indexed_face_touching_shells_split_as_one_logical_work() {
    let mut mesh = empty_mesh();
    append_box(&mut mesh, [-2.0, -1.0, -1.0], [0.0, 1.0, 1.0]);
    append_box(&mut mesh, [0.0, -1.0, -1.0], [2.0, 1.0, 1.0]);

    let split = split_with_separator_disc(&mesh, bridge_disc()).expect("touching union");

    assert!((split_gap(&split, bridge_disc().center, bridge_disc().normal) - 0.2).abs() < 1.0e-8);
}

#[test]
fn exact_position_triangle_soup_recovers_one_closed_shell() {
    let mut indexed = empty_mesh();
    append_box(&mut indexed, [-1.0; 3], [1.0; 3]);
    let mut soup = empty_mesh();
    for &index in &indexed.indices {
        soup.indices.push(soup.positions.len() as u64);
        soup.positions.push(indexed.positions[index as usize]);
    }

    let prepared = prepare_robust_solid(&soup).expect("STL-style soup");

    assert!((prepared.local_volume() - 8.0).abs() < 1.0e-8);
}

#[test]
fn edge_touching_triangle_soup_keeps_two_unambiguous_shells() {
    let mut indexed = empty_mesh();
    append_box(&mut indexed, [-1.0, -1.0, -1.0], [0.0, 0.0, 1.0]);
    append_box(&mut indexed, [0.0, 0.0, -1.0], [1.0, 1.0, 1.0]);
    let mut soup = empty_mesh();
    for &index in &indexed.indices {
        soup.indices.push(soup.positions.len() as u64);
        soup.positions.push(indexed.positions[index as usize]);
    }

    let prepared = prepare_robust_solid(&soup).expect("edge-touching soup shells");

    assert!((prepared.local_volume() - 4.0).abs() < 1.0e-10);
}

#[test]
fn microscopic_valid_solid_is_not_misclassified_as_a_separator_miss() {
    let mut mesh = empty_mesh();
    append_box(&mut mesh, [-1.0e-5; 3], [1.0e-5; 3]);
    let disc = SeparatorDisc {
        center: [0.0; 3],
        normal: [1.0, 0.0, 0.0],
        kerf_mm: 1.0e-5,
        radius_mm: 4.0,
    };

    let split = split_with_separator_disc(&mesh, disc).expect("microscopic split");

    assert!((split_gap(&split, disc.center, disc.normal) - disc.kerf_mm).abs() < 1.0e-12);
}

#[test]
fn microscopic_untouched_component_is_preserved_on_its_logical_side() {
    let mesh = cube_with_microscopic_component();

    let split = split_with_separator_disc(&mesh, bridge_disc()).expect("tiny component split");

    assert_eq!(split.report.part_a_physical_components, 2);
    assert_eq!(split.report.part_b_physical_components, 1);
    assert!(
        split
            .part_a
            .positions
            .iter()
            .any(|position| position[0] >= 3.0)
    );
}

#[test]
fn remote_untouched_component_may_cross_the_disc_plane_outside_its_radius() {
    let mut mesh = empty_mesh();
    append_box(&mut mesh, [-2.0, -0.5, -0.5], [2.0, 0.5, 0.5]);
    append_box(&mut mesh, [-1.0, 3.0, -0.5], [1.0, 4.0, 0.5]);
    let disc = SeparatorDisc {
        radius_mm: 1.5,
        ..bridge_disc()
    };

    let split = split_with_separator_disc(&mesh, disc)
        .expect("finite disc ignores a remote plane crossing");

    assert_eq!(split.report.part_a_physical_components, 2);
    assert_eq!(split.report.part_b_physical_components, 1);
    assert!(
        split
            .part_a
            .positions
            .iter()
            .any(|position| position[1] >= 3.0)
    );
    for part in [&split.part_a, &split.part_b] {
        validate_separator_clearance(
            &RobustMesh {
                positions: part.positions.clone(),
                indices: part.indices.clone(),
            },
            disc,
            1.0e-4,
        )
        .expect("finite separator clearance");
    }
}

#[test]
fn audit_mesh_edit_078_1_island_inside_cavity_keeps_material_volume() {
    let mut mesh = empty_mesh();
    append_box(&mut mesh, [-2.0; 3], [2.0; 3]);
    let cavity = append_box(&mut mesh, [-1.5; 3], [1.5; 3]);
    reverse_faces(&mut mesh, cavity);
    append_box(&mut mesh, [-0.5; 3], [0.5; 3]);

    let prepared = prepare_robust_solid(&mesh).expect("hollow solid with inner island");

    // 64 mm^3 outer - 27 mm^3 cavity + 1 mm^3 island.
    assert!((prepared.local_volume() - 38.0).abs() < 1.0e-8);
}
