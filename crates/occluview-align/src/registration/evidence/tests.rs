#![allow(clippy::panic, reason = "test assertions panic on unexpected evidence")]
use super::super::cloud::{Cloud, CloudBuilder};
use super::*;

const SAME: Meet = Meet {
    sign: 1.0,
    facing: FACING,
};

fn sheet(width: f64, lift: impl Fn(f64, f64) -> f64) -> Cloud {
    let mut gather = CloudBuilder::new(0.25);
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the test sheet width derives a small non-negative step count"
    )]
    let steps = (width / 0.25) as usize;
    let at = |i: usize, j: usize| {
        #[allow(
            clippy::cast_precision_loss,
            reason = "test grid indices are small integers"
        )]
        let (x, y) = (i as f64 * 0.25, j as f64 * 0.25);
        DVec3::new(x, y, lift(x, y))
    };
    for i in 0..steps {
        for j in 0..40 {
            gather.add_triangle([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            gather.add_triangle([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    gather.finish()
}

fn probes(cloud: &Cloud) -> Vec<Probe> {
    cloud
        .points
        .iter()
        .map(|point| Probe {
            position: point.position,
            normal: point.normal,
            area: point.area,
        })
        .collect()
}

#[test]
fn half_a_sheet_on_the_whole_shares_its_own_area_both_ways() {
    let bumps = |x: f64, y: f64| (x * 0.8).sin() + (y * 0.5).cos();
    let whole = sheet(20.0, bumps);
    let half = sheet(10.0, bumps);
    let forward = read_pose(
        &probes(&half),
        &|i| i % 2 == 0,
        &whole,
        Rigid::IDENTITY,
        SAME,
    );
    let backward = read_pose(&probes(&whole), &|_| false, &half, Rigid::IDENTITY, SAME);
    let evidence = combine_readings(&forward, &backward, [half.area(), whole.area()]);
    let Metric::Measured(overlap) = evidence.overlap_smaller else {
        panic!("overlap is measured");
    };
    assert!(overlap > 0.9, "{overlap}");
    let Metric::Measured([of_moving, of_fixed]) = evidence.coverage_05 else {
        panic!("coverage is measured");
    };
    assert!(
        of_moving > 0.9 && (0.4..0.6).contains(&of_fixed),
        "{of_moving} {of_fixed}"
    );
    let Metric::Measured(residual) = evidence.euclidean_mm else {
        panic!("residuals are measured");
    };
    assert!(residual.p95 < 0.02, "{residual:?}");
    assert!(evidence.holdout.is_complete());
    let Metric::Measured(values) = evidence.info_eigenvalues else {
        panic!("the bumpy sheet holds every motion");
    };
    assert!(values[0] > 1e-3, "{values:?}");
}

#[test]
fn a_flat_sheet_lets_three_motions_slide() {
    let flat = sheet(10.0, |_, _| 0.0);
    let reading = read_pose(&probes(&flat), &|_| true, &flat, Rigid::IDENTITY, SAME);
    let held = hold(&reading.correspondences).unwrap();
    assert_eq!(held.weak_twists.len(), 3, "{:?}", held.values);
}

#[test]
fn a_lifted_sheet_shares_nothing_beyond_the_common_distance() {
    let flat = sheet(10.0, |_, _| 0.0);
    let lifted = Rigid::new(glam::DQuat::IDENTITY, DVec3::new(0.0, 0.0, 0.8));
    let reading = read_pose(&probes(&flat), &|_| true, &flat, lifted, SAME);
    assert_eq!(reading.common, 0.0);
    let seated = Rigid::new(glam::DQuat::IDENTITY, DVec3::new(0.0, 0.0, 0.1));
    let reading = read_pose(&probes(&flat), &|_| true, &flat, seated, SAME);
    assert!(reading.seated > 0.9 * reading.queried);
}

#[test]
fn a_zero_eligible_area_leaves_coverage_unmeasured() {
    let empty = Reading::default();
    let evidence = combine_readings(&empty, &empty, [0.0, 10.0]);

    assert_eq!(
        evidence.coverage_02,
        Metric::Missing(MissingReason::NotEvaluated)
    );
    assert_eq!(
        evidence.overlap_smaller,
        Metric::Missing(MissingReason::NotEvaluated)
    );
}

#[test]
fn an_empty_surface_has_no_leave_out_drift() {
    let flat = sheet(10.0, |_, _| 0.0);
    let schedule = Schedule {
        meet: SAME,
        reaches: &[0.5],
        rounds: 1,
        stop: &|| None::<RefinementTermination>,
    };
    assert_eq!(
        left_out_drift(&[], &flat, Rigid::IDENTITY, DVec3::ZERO, &schedule),
        None
    );
}

#[test]
fn coverage_shares_are_capped_even_when_probe_area_overestimates() {
    let forward = Reading {
        seated: 120.0,
        common: 150.0,
        ..Reading::default()
    };
    let backward = Reading {
        seated: 25.0,
        common: 50.0,
        ..Reading::default()
    };
    let evidence = combine_readings(&forward, &backward, [100.0, 100.0]);
    assert_eq!(
        evidence.coverage_02,
        Metric::Measured([1.0, 0.25]),
        "shares cannot exceed one"
    );
    assert_eq!(
        evidence.coverage_05,
        Metric::Measured([1.0, 0.5]),
        "shares cannot exceed one"
    );
}

#[test]
fn audit_align_004_2_combine_readings_marks_empty_support_missing() {
    let flat = sheet(10.0, |_, _| 0.0);
    let away = Rigid::new(glam::DQuat::IDENTITY, DVec3::new(0.0, 0.0, 0.8));
    let forward = read_pose(&probes(&flat), &|_| true, &flat, away, SAME);
    let backward = read_pose(&probes(&flat), &|_| false, &flat, away, SAME);
    let evidence = combine_readings(&forward, &backward, [flat.area(), flat.area()]);
    assert_eq!(
        evidence.orientation_fraction,
        Metric::Missing(MissingReason::NoSupport)
    );
    assert_eq!(
        evidence.inlier_ratio,
        Metric::Missing(MissingReason::NoSupport)
    );
    assert_eq!(
        evidence.reciprocal_fraction,
        Metric::Missing(MissingReason::NoSupport)
    );
}
