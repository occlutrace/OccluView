use super::read_triangle;

#[test]
fn corner_lists_that_are_not_three_indices_are_rejected() {
    let positions = [0.0; 9];
    assert!(read_triangle(&positions, 3, &[0, 1]).is_none());
    assert!(read_triangle(&positions, 3, &[0, 1, 2, 0]).is_none());
    assert!(read_triangle(&positions, 3, &[0, 1, 2]).is_some());
}

#[test]
fn triangles_with_out_of_range_or_non_finite_corners_are_rejected() {
    let positions = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    assert!(read_triangle(&positions, 2, &[0, 1, 2]).is_none());
    assert!(read_triangle(&positions[..8], 3, &[0, 1, 2]).is_none());
    let mut non_finite = positions;
    non_finite[4] = f32::NAN;
    assert!(read_triangle(&non_finite, 3, &[0, 1, 2]).is_none());
    assert!(read_triangle(&positions, 3, &[0, 1, 2]).is_some());
}
