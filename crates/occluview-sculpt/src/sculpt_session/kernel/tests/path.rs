use super::fixtures::*;
use crate::sculpt_session::PathSample;
use crate::sculpt_session::kernel::*;

#[test]
fn step_dabs_caps_a_long_sweep_at_sixteen() {
    let mut session = grid_session(1, 1.0, 0.0);
    session.dab_path = vec![
        PathSample {
            point: DVec3::ZERO,
            triangle: 0,
        },
        PathSample {
            point: DVec3::new(320.0, 0.0, 0.0),
            triangle: 1,
        },
    ];
    session.dab_path_spacing = 20.0;
    assert_eq!(session.step_dabs(), 16);
}

#[test]
fn path_distance_reports_infinity_until_two_points_exist() {
    let mut session = grid_session(1, 1.0, 0.0);
    assert!(session.path_distance(DVec3::ZERO).is_infinite());
    session.dab_path = vec![PathSample {
        point: DVec3::ZERO,
        triangle: 0,
    }];
    assert!(
        session
            .path_distance(DVec3::new(1.0, 0.0, 0.0))
            .is_infinite()
    );
    session.dab_path.push(PathSample {
        point: DVec3::new(2.0, 0.0, 0.0),
        triangle: 1,
    });
    assert_eq!(session.path_distance(DVec3::new(1.0, 1.0, 0.0)), 1.0);
}
