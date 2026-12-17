use super::*;

#[test]
fn segment_stamp_weight_integrates_ball_and_knife_through_the_peak() {
    let segment = DVec3::new(2.0, 0.0, 0.0);
    let offset = DVec3::new(1.0, 0.0, 0.0);
    let expected = 2.0 / 3.0;
    for tip in [TipStamp::Ball, TipStamp::Knife] {
        let found = segment_stamp_weight(tip, offset, segment, 1.0);
        assert!(
            (found - expected).abs() < 1e-12,
            "{tip:?} integrated {found}, expected {expected}"
        );
    }
}

#[test]
fn segment_stamp_weight_integrates_off_center_ball_share() {
    let segment = DVec3::new(1.0, 0.0, 0.0);
    let offset = DVec3::new(0.5, 0.0, 0.0);
    let found = segment_stamp_weight(TipStamp::Ball, offset, segment, 1.0);
    let expected = 7.0 / 12.0;
    assert!(
        (found - expected).abs() < 1e-12,
        "integrated {found}, expected {expected}"
    );
}

#[test]
fn segment_stamp_weight_integrates_cylinder_plateau_and_shoulders() {
    let segment = DVec3::new(2.0, 0.0, 0.0);
    let offset = DVec3::new(1.0, 0.0, 0.0);
    let found = segment_stamp_weight(TipStamp::Cylinder, offset, segment, 1.0);
    assert!((found - 1.8).abs() < 1e-12, "integrated {found}");
}
