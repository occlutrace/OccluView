use super::rim_exceeds_size_cap;
use crate::MeshEditOptions;

#[test]
fn selection_raises_the_edge_cap_to_the_close_holes_ceiling() {
    let options = MeshEditOptions {
        max_boundary_loop: 10,
        ..MeshEditOptions::default()
    };
    let boundary_loop = vec![0_usize; 100];
    assert!(
        !rim_exceeds_size_cap(&boundary_loop, 0.0, true, options),
        "a selection raises the edge cap to the ceiling"
    );
    assert!(
        rim_exceeds_size_cap(&boundary_loop, 0.0, false, options),
        "without a selection the option limit applies"
    );
}

#[test]
fn rim_perimeter_cap_is_exceeded_only_above_the_limit() {
    let options = MeshEditOptions {
        max_rim_perimeter_mm: Some(2.0),
        ..MeshEditOptions::default()
    };
    let boundary_loop = [0_usize, 1, 2];
    assert!(!rim_exceeds_size_cap(&boundary_loop, 2.0, false, options));
    assert!(rim_exceeds_size_cap(&boundary_loop, 2.5, false, options));
}
