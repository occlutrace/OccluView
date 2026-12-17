use super::*;

#[test]
fn a_face_collapsed_below_one_percent_of_its_area_is_flipped() {
    let baseline = TriangleMeasure::new([
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(1.0, 0.0, 0.0),
        DVec3::new(0.0, 1.0, 0.0),
    ]);
    let shrunken = TriangleMeasure::new([
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(0.09, 0.0, 0.0),
        DVec3::new(0.0, 0.09, 0.0),
    ]);
    assert!(SculptSession::triangle_flipped(baseline, shrunken));
}

#[test]
fn a_face_reversed_past_120_degrees_is_not_safe() {
    let baseline = TriangleMeasure::new([
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(1.0, 0.0, 0.0),
        DVec3::new(0.0, 1.0, 0.0),
    ]);
    let reversed = TriangleMeasure::new([
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(0.0, 1.0, 0.0),
        DVec3::new(1.0, 0.0, 0.0),
    ]);
    assert!(SculptSession::triangle_final_is_safe(
        baseline.points,
        baseline.points
    ));
    assert!(!SculptSession::triangle_final_is_safe(
        baseline.points,
        reversed.points
    ));
}
