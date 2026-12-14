use super::super::remesh::link_edges_are_one_fan;

#[test]
fn link_edges_form_one_fan_only_for_a_single_path_or_cycle() {
    assert!(link_edges_are_one_fan(&[]));
    assert!(link_edges_are_one_fan(&[(0, 1), (1, 2), (2, 3)]));
    assert!(link_edges_are_one_fan(&[(0, 1), (1, 2), (2, 0)]));
    assert!(!link_edges_are_one_fan(&[(0, 1), (2, 3)]));
    assert!(!link_edges_are_one_fan(&[(0, 1), (1, 0)]));
    assert!(!link_edges_are_one_fan(&[(0, 1), (1, 2), (1, 3)]));
}
