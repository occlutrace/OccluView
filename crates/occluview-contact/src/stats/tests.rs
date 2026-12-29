use super::*;

#[test]
fn a_shape_mismatch_returns_the_default() {
    let positions = [0.0; 9];
    let indices = [0, 1, 2];
    assert_eq!(
        compute_contact_stats(&positions, &indices, &[0.0; 2]),
        ContactStats::default()
    );
    assert_eq!(
        compute_contact_stats(&positions, &[0, 1], &[0.0; 3]),
        ContactStats::default()
    );
    assert_eq!(
        compute_contact_stats(&[0.0; 8], &indices, &[0.0; 3]),
        ContactStats::default()
    );
}

#[test]
fn a_degenerate_face_with_touching_values_adds_no_contact_or_area() {
    let cases: [([f32; 9], [u32; 3]); 3] = [
        // Repeated corners.
        ([0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0], [0, 1, 2]),
        // Collinear corners.
        ([0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 2.0, 0.0, 0.0], [0, 1, 2]),
        // Doubled area below MIN_DOUBLE_AREA (1e-12): cross length 1e-13.
        ([0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0e-13, 0.0], [0, 1, 2]),
    ];
    for (positions, indices) in cases {
        let stats = compute_contact_stats(&positions, &indices, &[0.0; 3]);
        assert_eq!(
            stats,
            ContactStats::default(),
            "a degenerate face must add no contact area or cluster"
        );
    }
}

#[test]
#[allow(
    clippy::float_cmp,
    reason = "penetration threshold test compares the exact floor and epsilon"
)]
fn penetration_at_or_inside_the_epsilon_is_not_counted() {
    assert_eq!(deepest_penetration(&[]), 0.0);
    assert_eq!(deepest_penetration(&[0.0, -0.000_5, -0.001]), 0.0);
    assert_eq!(
        deepest_penetration(&[-0.002, -0.000_5]),
        f64::from(0.002_f32)
    );
}
