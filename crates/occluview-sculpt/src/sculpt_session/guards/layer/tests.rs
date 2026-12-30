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

#[test]
fn audit_sculpt_089_2_smooth_keeps_min_session_area_ratio() {
    let mut session = SculptSession::new(
        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        vec![0, 1, 2],
    )
    .expect("valid mesh fixture");
    session.snapshot_generation = 1;
    session.snapshot_stamp.fill(1);
    for group in 0..3u32 {
        let point = session.group_v(group);
        session.pre_pos[group as usize] = [point.x as f32, point.y as f32, point.z as f32];
    }
    let baseline =
        TriangleMeasure::new([session.group_v(0), session.group_v(1), session.group_v(2)])
            .double_area;
    // Moving both legs from 1.0 mm to 0.3 mm keeps the shape and quality but keeps
    // 0.09 of the doubled area, below the documented 0.15 reference share.
    let proposals: [(u32, DVec3); 2] = [
        (1, DVec3::new(0.3, 0.0, 0.0)),
        (2, DVec3::new(0.0, 0.3, 0.0)),
    ];
    session.commit_even_layer(&proposals, BrushMode::Smooth);
    let now = TriangleMeasure::new([session.group_v(0), session.group_v(1), session.group_v(2)]);
    assert!(
        now.double_area >= baseline * MIN_SESSION_AREA_RATIO,
        "Smooth left doubled area {} of baseline {baseline}, below the {} share floor",
        now.double_area,
        MIN_SESSION_AREA_RATIO
    );
}
