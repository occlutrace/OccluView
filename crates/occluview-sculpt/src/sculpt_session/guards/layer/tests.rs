use super::*;

#[test]
fn taper_caps_snapshot_neighbors_one_step_above_the_seed() {
    let mut session = SculptSession::new(
        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        vec![0, 1, 2],
    )
    .expect("valid mesh fixture");
    session.snapshot_generation = 1;
    session.snapshot_stamp.fill(1);
    session.rollback_factor = vec![0.0, 1.0, 1.0];
    session.taper_layer_factors(&[0]);
    assert_eq!(session.rollback_factor, vec![0.0, 0.125, 0.125]);
}
