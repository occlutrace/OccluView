use super::super::cloud::CloudBuilder;
use super::*;
use glam::DQuat;

fn bumpy(spacing: f64) -> Cloud {
    let height = |x: f64, y: f64| (x * 0.9).sin() * 1.5 + (y * 0.6).cos() * (x * 0.3).sin();
    let at = |i: usize, j: usize| {
        #[expect(
            clippy::cast_precision_loss,
            reason = "test grid indices are small integers"
        )]
        let (x, y) = (i as f64 * 0.25, j as f64 * 0.25);
        DVec3::new(x, y, height(x, y))
    };
    let mut gather = CloudBuilder::new(spacing);
    for i in 0..80 {
        for j in 0..80 {
            gather.add_triangle([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            gather.add_triangle([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    gather.finish()
}

fn plan<'a>(
    sign: f64,
    reaches: &'a [f64],
    rounds: u32,
    stop: &'a (dyn Fn() -> Option<RefinementTermination> + Sync),
) -> Schedule<'a> {
    Schedule {
        meet: Meet { sign, facing: 0.5 },
        reaches,
        rounds,
        stop,
    }
}

fn probes(cloud: &Cloud, keep: impl Fn(DVec3) -> bool) -> Vec<Probe> {
    cloud
        .points
        .iter()
        .filter(|point| keep(point.position))
        .map(|point| Probe {
            position: point.position,
            normal: point.normal,
            area: point.area,
        })
        .collect()
}

#[test]
fn a_part_of_a_surface_seats_back_on_the_whole() {
    let fixed = bumpy(0.3);
    let part = probes(&fixed, |p| p.x < 10.);
    let away = Rigid::new(
        DQuat::from_axis_angle(DVec3::new(0.2, 0.5, 0.8).normalize(), 0.05),
        DVec3::new(0.4, -0.3, 0.25),
    );
    let seated = seat(&part, &fixed, away, &plan(1., &[2., 1., 0.6], 30, &|| None));
    let worst = part
        .iter()
        .map(|probe| seated.pose.apply(probe.position).distance(probe.position))
        .fold(0., f64::max);
    assert!(worst < 0.02, "{worst} after {} rounds", seated.rounds);
    assert_eq!(seated.termination, RefinementTermination::StepSmall);
}

#[test]
fn surfaces_facing_apart_do_not_pair_unless_asked() {
    let fixed = bumpy(0.3);
    let all = probes(&fixed, |_| true);
    let none = seat(
        &all,
        &fixed,
        Rigid::IDENTITY,
        &plan(-1., &[1.], 5, &|| None),
    );
    assert_eq!(none.termination, RefinementTermination::NoCorrespondences);
    let flipped: Vec<Probe> = all
        .iter()
        .map(|probe| Probe {
            normal: -probe.normal,
            ..*probe
        })
        .collect();
    let some = seat(
        &flipped,
        &fixed,
        Rigid::IDENTITY,
        &plan(-1., &[1.], 5, &|| None),
    );
    assert_eq!(some.termination, RefinementTermination::StepSmall);
}

#[test]
fn a_stop_request_is_reported() {
    let fixed = bumpy(0.5);
    let all = probes(&fixed, |_| true);
    let ended = || Some(RefinementTermination::Deadline);
    let seated = seat(&all, &fixed, Rigid::IDENTITY, &plan(1., &[1.], 5, &ended));
    assert_eq!(seated.termination, RefinementTermination::Deadline);
    assert_eq!(seated.rounds, 0);
}

#[test]
fn a_stop_request_during_pairing_discards_the_round() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let fixed = bumpy(0.5);
    let all = probes(&fixed, |_| true);
    let asked = AtomicUsize::new(0);
    let stop =
        || (asked.fetch_add(1, Ordering::Relaxed) > 0).then_some(RefinementTermination::Cancelled);
    let start = Rigid::new(DQuat::from_rotation_z(0.02), DVec3::new(0.2, 0., 0.));
    let seated = seat(&all, &fixed, start, &plan(1., &[1.], 3, &stop));
    assert_eq!(seated.termination, RefinementTermination::Cancelled);
    assert_eq!(seated.rounds, 0);
    assert_eq!(seated.pose, start);
}

#[test]
fn support_is_zero_when_no_probe_reaches() {
    let fixed = bumpy(0.5);
    let all = probes(&fixed, |_| true);
    let meet = Meet {
        sign: 1.,
        facing: 0.5,
    };
    let far = Rigid::new(DQuat::IDENTITY, DVec3::new(0., 0., 10.));
    assert_eq!(support(&all, &fixed, far, 1., meet), 0.);
    assert!(support(&all, &fixed, Rigid::IDENTITY, 1., meet) > 0.);
}

#[test]
fn a_zero_round_schedule_keeps_the_start_and_reports_the_iteration_limit() {
    let fixed = bumpy(0.5);
    let all = probes(&fixed, |_| true);
    let start = Rigid::new(DQuat::from_rotation_z(0.01), DVec3::new(0.1, 0., 0.));
    let seated = seat(&all, &fixed, start, &plan(1., &[1.], 0, &|| None));
    assert_eq!(seated.pose, start);
    assert_eq!(seated.rounds, 0);
    assert_eq!(seated.termination, RefinementTermination::IterationLimit);
}
