use glam::DVec3;

use crate::sculpt_session::SculptSession;

#[test]
fn sheet_axis_epoch_skips_the_unset_sentinel() {
    let mut session = SculptSession::new(
        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        vec![0, 1, 2],
    )
    .expect("valid mesh fixture");
    assert!(session.sheet_axis_of(0).dot(DVec3::Z) > 0.99);
    session.sheet_axis_epoch = u32::MAX - 1;
    session.invalidate_sheet_state(false);
    let axis = session.sheet_axis_of(0).normalize_or_zero();
    assert!(
        axis.dot(DVec3::Z) > 0.99,
        "untouched group was treated as assigned at epoch u32::MAX: axis {axis:?}"
    );
}

#[test]
fn stroke_normal_epoch_skips_the_unset_sentinel() {
    let mut session = SculptSession::new(
        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        vec![0, 1, 2],
    )
    .expect("valid mesh fixture");
    session.stroke_epoch = u32::MAX - 1;
    session.start_stroke();
    let normal = session.stroke_start_normal(0);
    assert!(
        normal.dot(DVec3::Z) > 0.99,
        "stroke normal was treated as cached at epoch u32::MAX: normal {normal:?}"
    );
}
