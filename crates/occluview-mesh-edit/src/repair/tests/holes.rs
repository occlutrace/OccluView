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
