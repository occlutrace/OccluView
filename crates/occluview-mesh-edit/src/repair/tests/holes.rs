use super::*;

#[test]
fn pinhole_is_filled_and_natural_boundary_stays_open() {
    let cup = cup_with_pinhole(40);
    let result = repair(&cup);
    assert_eq!(result.report.filled_holes, 1);
    assert_eq!(result.report.open_rims_left, 1);
    assert!(result.report.warnings.is_empty());
    assert_eq!(result.mesh.triangle_count(), cup.triangle_count() + 1);
    assert_eq!(one_face_edge_count(&result.mesh), 40);
}

#[test]
fn pinhole_fill_is_idempotent() {
    let once = repair(&cup_with_pinhole(40));
    let twice = repair(&once.mesh);
    assert!(!twice.report.changed_content());
    assert_eq!(twice.mesh, once.mesh);
}

#[test]
fn a_shell_closed_by_filling_is_flipped_outward_in_the_same_repair() {
    let solid = signed_volume(&cube());
    assert!((solid - 1.0).abs() < 1e-12, "unit cube volume was {solid}");

    let mut inverted = cube();
    for triangle in inverted.indices.as_chunks_mut::<3>().0 {
        triangle.swap(1, 2);
    }
    inverted.indices.truncate(inverted.indices.len() - 3);

    let result = repair(&inverted);
    assert_eq!(result.report.filled_holes, 1);
    let volume = signed_volume(&result.mesh);
    assert!(
        volume > 0.0,
        "the filled shell must face outward, signed volume was {volume}"
    );
    assert!(
        (volume - solid).abs() < 1e-9,
        "repaired volume {volume} must equal the solid volume {solid}"
    );
}
