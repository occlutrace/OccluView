use super::fixtures::grid_session;
use crate::RemeshPolicy;
use crate::sculpt_session::kernel::{SculptSession, input_spacing_mm};

#[test]
fn input_spacing_is_the_area_weighted_median_middle_edge() {
    let verts = [
        0.0_f32, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 2.0, 0.0, 10.0, 0.0, 0.0, 11.0, 0.0, 0.0, 10.0, 1.0,
        0.0,
    ];
    let tris = [0_u32, 1, 2, 3, 4, 5];
    // The larger face dominates the area weight, so the median is its middle edge.
    assert_eq!(input_spacing_mm(&verts, &tris), 2.0);

    let flat = [0.0_f32; 9];
    assert!(input_spacing_mm(&flat, &[0, 1, 2]).is_nan());
}

#[test]
fn remesh_target_is_the_smaller_of_input_spacing_and_policy() {
    let policy = RemeshPolicy::standard();
    let session = grid_session(8, 0.5, 0.0);
    assert_eq!(
        session.target_edge_mm(8.0, &policy),
        Some(0.5),
        "the input spacing caps a larger policy target"
    );
    assert_eq!(
        session.target_edge_mm(1.0, &policy),
        policy.target_for_radius(1.0),
        "a smaller policy target is used unchanged"
    );
}

#[test]
fn input_spacing_uses_the_second_longest_edge_of_a_scalene_face() {
    let verts = [0.0_f32, 0.0, 0.0, 3.0, 0.0, 0.0, 0.0, 4.0, 0.0];
    let tris = [0_u32, 1, 2];
    assert_eq!(input_spacing_mm(&verts, &tris), 4.0);
}

#[test]
fn remesh_target_uses_policy_when_input_spacing_is_nan() {
    let session = SculptSession::new(Vec::new(), Vec::new()).expect("empty mesh fixture");
    let policy = RemeshPolicy::standard();
    let radius = 2.0;
    assert_eq!(
        session.target_edge_mm(radius, &policy),
        policy.target_for_radius(radius)
    );
}
