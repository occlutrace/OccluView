use glam::{DQuat, DVec3};

use super::*;

fn surface(index: u32) -> (DVec3, DVec3) {
    let t = f64::from(index);
    let point = DVec3::new(
        (t * 0.61).sin() * 25.,
        (t * 0.37).cos() * 18.,
        (t * 0.83).sin() * 9.,
    );
    (point, (point + DVec3::new(0., 0., 40.)).normalize())
}

fn pairs(truth: Rigid, right: u32, wrong: u32) -> Vec<Pairing> {
    (0..right + wrong)
        .map(|i| {
            let (moving, moving_normal) = surface(i);
            let (to, to_normal) = if i < right {
                (moving, moving_normal)
            } else {
                surface(i * 7 + 13)
            };
            Pairing {
                moving,
                moving_normal,
                fixed: truth.apply(to),
                fixed_normal: truth.rotation * to_normal,
            }
        })
        .collect()
}

#[test]
fn the_motion_of_a_few_right_pairs_is_found_among_many_wrong_ones() {
    let truth = Rigid::new(
        DQuat::from_axis_angle(DVec3::new(0.6, -0.2, 0.7).normalize(), 2.4),
        DVec3::new(30., -12., 8.),
    );
    let all = pairs(truth, 40, 760);
    let found = consensus(&all, 1., 8, &|| false);
    let best = found.first().unwrap();
    assert!(best.support >= 40, "{}", best.support);
    for i in 0..40 {
        let (point, _) = surface(i);
        assert!(best.pose.apply(point).distance(truth.apply(point)) < 0.5);
    }
}

#[test]
fn pairs_without_a_common_motion_give_nothing_strong() {
    let truth = Rigid::IDENTITY;
    let all = pairs(truth, 0, 400);
    let found = consensus(&all, 1., 8, &|| false);
    assert!(found.iter().all(|h| h.support < 12), "{found:?}");
}

#[test]
fn a_stop_request_ends_the_search() {
    let all = pairs(Rigid::IDENTITY, 40, 100);
    assert!(consensus(&all, 1., 8, &|| true).is_empty());
}

#[test]
fn a_stop_request_between_seeds_ends_the_search() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let asked = AtomicUsize::new(0);
    let all = pairs(Rigid::IDENTITY, 40, 100);
    let found = consensus(&all, 1., 8, &|| asked.fetch_add(1, Ordering::Relaxed) >= 1);
    assert!(found.is_empty());
    assert!(asked.load(Ordering::Relaxed) >= 2);
}

#[test]
fn the_motion_limit_caps_the_answer() {
    let all = pairs(Rigid::IDENTITY, 40, 100);
    let found = consensus(&all, 1., 1, &|| false);

    assert_eq!(found.len(), 1);
    assert!(found[0].support >= 40, "{}", found[0].support);
}

#[test]
fn a_motion_within_the_follow_distance_is_a_repeat() {
    let all = pairs(Rigid::IDENTITY, 6, 0);
    let found = [Hypothesis {
        pose: Rigid::IDENTITY,
        support: 6,
    }];
    let edge = Rigid::new(DQuat::IDENTITY, DVec3::new(1.5, 0., 0.));
    let far = Rigid::new(DQuat::IDENTITY, DVec3::new(2., 0., 0.));
    assert!(repeats(&found, &all, edge, 1.5, 1));
    assert!(!repeats(&found, &all, far, 1.5, 1));
}

#[test]
fn refit_returns_the_followers_of_the_pose_it_returns() {
    let follow = 1.0;
    let pairs: Vec<Pairing> = [0.0, 0.0, 0.0, 1.95, 1.7, 1.4]
        .into_iter()
        .map(|z| Pairing {
            moving: DVec3::ZERO,
            moving_normal: DVec3::Z,
            fixed: DVec3::new(0.0, 0.0, z),
            fixed_normal: DVec3::Z,
        })
        .collect();
    let start = Rigid::new(DQuat::IDENTITY, DVec3::new(0.0, 0.0, 1.0));

    let (pose, followers) = refit_to_followers(&pairs, start, follow);

    let expected: Vec<usize> = (0..pairs.len())
        .filter(|&i| {
            pose.apply(pairs[i].moving).distance_squared(pairs[i].fixed) <= follow * follow
        })
        .collect();
    assert_eq!(followers, expected);
}

#[test]
fn pairs_at_the_minimum_apart_distance_agree() {
    let a = Pairing {
        moving: DVec3::ZERO,
        moving_normal: DVec3::Z,
        fixed: DVec3::ZERO,
        fixed_normal: DVec3::Z,
    };
    let at = |x: f64| Pairing {
        moving: DVec3::new(x, 0., 0.),
        moving_normal: DVec3::Z,
        fixed: DVec3::new(x, 0., 0.),
        fixed_normal: DVec3::Z,
    };
    assert!(agree(&a, &at(4.), 1.));
    assert!(!agree(&a, &at(3.999), 1.));
}
