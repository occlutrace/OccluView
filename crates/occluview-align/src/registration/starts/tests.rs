use super::super::cloud::CloudBuilder;
use super::*;

fn probes(count: u32) -> Vec<Probe> {
    (0..count)
        .map(|i| Probe {
            position: DVec3::new(f64::from(i), f64::from(i % 7), 0.),
            normal: DVec3::Z,
            area: 1.,
        })
        .collect()
}

fn start(shift: f64, support: f64, origin: SeedOrigin) -> Start {
    Start {
        pose: Rigid::new(DQuat::IDENTITY, DVec3::new(shift, 0., 0.)),
        origin,
        proposal: 0,
        sign: 1.,
        given: origin == SeedOrigin::Start,
        support,
        termination: RefinementTermination::NotStarted,
    }
}

#[test]
fn a_shortlist_keeps_distinct_starts_best_first_and_every_given_one() {
    let probes = probes(100);
    let mut starts = vec![
        start(0., 10., SeedOrigin::FeatureSame),
        start(0.1, 30., SeedOrigin::FeatureSame),
        start(5., 20., SeedOrigin::PrincipalFrame),
        start(9., 5., SeedOrigin::PrincipalFrame),
        start(20., 1., SeedOrigin::Start),
    ];
    shortlist(&mut starts, &probes, 1., 2);
    let shifts: Vec<f64> = starts.iter().map(|s| s.pose.translation.x).collect();
    assert_eq!(shifts, [0.1, 5., 20.]);
    assert!((apart(&starts[0].pose, &starts[1].pose, &probes) - 4.9).abs() < 1e-12);
}

#[test]
fn same_sign_starts_exactly_the_minimum_apart_are_both_kept() {
    let probes = probes(100);
    let mut starts = vec![
        start(0., 10., SeedOrigin::FeatureSame),
        start(1., 9., SeedOrigin::FeatureSame),
    ];
    shortlist(&mut starts, &probes, 1., 2);
    let shifts: Vec<f64> = starts.iter().map(|s| s.pose.translation.x).collect();
    assert_eq!(shifts, [0., 1.]);
}

#[test]
fn opposite_facing_starts_survive_a_shortlist_at_the_same_pose() {
    let probes = probes(10);
    let mut starts = vec![
        start(0., 10., SeedOrigin::FeatureSame),
        start(0., 9., SeedOrigin::FeatureSame),
    ];
    starts[1].sign = -1.;
    shortlist(&mut starts, &probes, 1., 2);
    assert_eq!(starts.len(), 2);
    assert!(starts.iter().any(|start| start.sign < 0.));
}

#[test]
fn starts_are_numbered_within_their_origin() {
    let mut starts = Starts::default();
    starts.add(Rigid::IDENTITY, SeedOrigin::Start, 1.);
    starts.add(Rigid::IDENTITY, SeedOrigin::FeatureSame, 1.);
    starts.add(Rigid::IDENTITY, SeedOrigin::FeatureSame, 1.);
    let numbers: Vec<u32> = starts.0.iter().map(|start| start.proposal).collect();
    assert_eq!(numbers, [0, 0, 1]);
    assert!(starts.0[0].given && !starts.0[1].given);
    assert_eq!(starts.next_proposal(SeedOrigin::FeatureSame), 2);
}

#[test]
fn principal_frames_bring_a_turned_box_home() {
    let truth = Rigid::new(
        DQuat::from_axis_angle(DVec3::new(0.3, 0.8, -0.5).normalize(), 1.3),
        DVec3::new(7., -4., 2.),
    );
    let cloud = |pose: Rigid| {
        let mut gather = CloudBuilder::new(1.);
        let size = DVec3::new(12., 6., 2.);
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for side in [0., 1.] {
                let corner = |a: f64, b: f64| {
                    let mut point = DVec3::ZERO;
                    point[axis] = side * size[axis];
                    point[u] = a * size[u];
                    point[v] = b * size[v];
                    pose.apply(point)
                };
                gather.add_triangle([corner(0., 0.), corner(1., 0.), corner(1., 1.)]);
                gather.add_triangle([corner(0., 0.), corner(1., 1.), corner(0., 1.)]);
            }
        }
        gather.finish()
    };
    let (moving, fixed) = (cloud(Rigid::IDENTITY), cloud(truth));
    let found = principal(&moving, &fixed);
    assert_eq!(found.len(), 4);
    let probe = DVec3::new(12., 6., 2.);
    let best = found
        .iter()
        .map(|pose| pose.apply(probe).distance(truth.apply(probe)))
        .fold(f64::INFINITY, f64::min);
    assert!(best < 0.2, "{best}");
}

#[test]
fn a_support_tie_shortlists_by_family_then_proposal() {
    let probes = probes(100);
    let mut starts = vec![
        start(10., 5., SeedOrigin::PrincipalFrame),
        start(20., 5., SeedOrigin::FeatureSame),
        start(30., 5., SeedOrigin::FeatureSame),
    ];
    starts[1].proposal = 1;
    shortlist(&mut starts, &probes, 1., 2);
    let kept: Vec<f64> = starts.iter().map(|s| s.pose.translation.x).collect();
    assert_eq!(kept, [30., 20.]);
}

#[test]
fn apart_is_zero_without_probes() {
    let first = Rigid::new(DQuat::IDENTITY, DVec3::ZERO);
    let second = Rigid::new(DQuat::IDENTITY, DVec3::new(1., 0., 0.));
    assert_eq!(apart(&first, &second, &[]), 0.);
}
