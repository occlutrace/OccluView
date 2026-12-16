use crate::sculpt_session::kernel::remesh::link_edges_are_one_fan;

#[test]
fn link_edges_form_one_fan_only_for_a_single_path_or_cycle() {
    assert!(link_edges_are_one_fan(&[]));
    assert!(link_edges_are_one_fan(&[(0, 1), (1, 2), (2, 3)]));
    assert!(link_edges_are_one_fan(&[(0, 1), (1, 2), (2, 0)]));
    assert!(!link_edges_are_one_fan(&[(0, 1), (2, 3)]));
    assert!(!link_edges_are_one_fan(&[(0, 1), (1, 0)]));
    assert!(!link_edges_are_one_fan(&[(0, 1), (1, 2), (1, 3)]));
}

#[test]
fn link_edges_form_one_fan_above_the_inline_capacity() {
    let cycle: Vec<(u32, u32)> = (0..40).map(|index| (index, (index + 1) % 40)).collect();
    assert!(link_edges_are_one_fan(&cycle));
    let mut branched = cycle.clone();
    branched.push((0, 20));
    assert!(!link_edges_are_one_fan(&branched));
}

#[test]
fn link_edges_are_one_fan_rejects_self_loops() {
    assert!(!link_edges_are_one_fan(&[(0, 0)]));
}
