use super::super::input_spacing_mm;

#[test]
fn input_spacing_is_the_area_weighted_median_middle_edge() {
    let verts = [
        0.0_f32, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 2.0, 0.0,
        10.0, 0.0, 0.0, 11.0, 0.0, 0.0, 10.0, 1.0, 0.0,
    ];
    let tris = [0_u32, 1, 2, 3, 4, 5];
    // The larger face dominates the area weight, so the median is its middle edge.
    assert_eq!(input_spacing_mm(&verts, &tris), 2.0);

    let flat = [0.0_f32; 9];
    assert!(input_spacing_mm(&flat, &[0, 1, 2]).is_nan());
}
