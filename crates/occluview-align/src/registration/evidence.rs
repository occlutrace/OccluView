//! Shared surface between two scans and how well it agrees.

use std::collections::HashSet;

use glam::DVec3;
use rayon::prelude::*;

use super::seat::{Meet, Probe, Schedule, Target, pairs, seat, tukey_weight};
use super::solve::{eigen, positive, solve_symmetric};
use crate::{
    CandidateEvidence, Metric, MissingReason, PassStatus, RefinementTermination, ResidualSummary,
    Rigid,
};

/// Common surface cutoff in millimeters; requires an accepted facing.
pub(super) const COMMON_MM: f64 = 0.5;

const SEATED_MM: f64 = 0.2;

/// Smallest accepted `sign` times the cosine between the turned moving normal and the
/// target normal.
pub(super) const FACING: f64 = 0.5;

const SIZE_PAIRS: usize = 200;

const MIN_RADIUS_MM: f64 = 0.5;

const WEAK_SHARE: f64 = 1e-6;

#[derive(Clone, Copy, Debug)]
pub(super) struct Hit {
    at: DVec3,
    normal: DVec3,
    distance: f64,
    area: f64,
    trained: bool,
}

#[derive(Default)]
pub(super) struct Reading {
    queried: f64,
    near: f64,
    common: f64,
    seated: f64,
    score: f64,
    cells: u32,
    pub correspondences: Vec<Hit>,
}

/// Read `probes` under `pose` against `target`; `trained(ordinal)` marks probes that seat the pose.
#[allow(
    clippy::cast_possible_truncation,
    reason = "1 mm cell coordinates floor into i64 cell indices"
)]
pub(super) fn read_pose<T: Target>(
    probes: &[Probe],
    trained: &(dyn Fn(usize) -> bool + Sync),
    target: &T,
    pose: Rigid,
    meet: Meet,
) -> Reading {
    let found: Vec<Option<(DVec3, DVec3, f64, bool)>> = probes
        .par_iter()
        .map_init(
            || target.scratch(),
            |scratch, probe| {
                let at = pose.apply(probe.position);
                let (distance, normal) = target.distance(scratch, at, COMMON_MM)?;
                let facing = meet.allows(pose.rotation * probe.normal, normal);
                Some((at, normal, distance, facing))
            },
        )
        .collect();
    let mut reading = Reading::default();
    let mut cells = HashSet::new();
    for (ordinal, (probe, hit)) in probes.iter().zip(&found).enumerate() {
        reading.queried += probe.area;
        let Some((at, normal, distance, facing)) = *hit else {
            continue;
        };
        reading.near += probe.area;
        if !facing {
            continue;
        }
        reading.common += probe.area;
        if distance <= SEATED_MM {
            reading.seated += probe.area;
        }
        let ratio = distance / COMMON_MM;
        reading.score += tukey_weight(probe.area, ratio);
        cells.insert([
            at.x.floor() as i64,
            at.y.floor() as i64,
            at.z.floor() as i64,
        ]);
        reading.correspondences.push(Hit {
            at,
            normal,
            distance,
            area: probe.area,
            trained: trained(ordinal),
        });
    }
    reading.cells = u32::try_from(cells.len()).unwrap_or(u32::MAX);
    reading
}

fn residual_summary<'a>(shared: impl Iterator<Item = &'a Hit>) -> Option<ResidualSummary> {
    let mut values: Vec<(f64, f64)> = shared.map(|s| (s.distance, s.area)).collect();
    values.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total: f64 = values.iter().map(|v| v.1).sum();
    if !positive(total) {
        return None;
    }
    let quantile = |share: f64| {
        let mut passed = 0.0;
        values
            .iter()
            .find(|(_, area)| {
                passed += area;
                passed >= total * share
            })
            .map_or(0.0, |v| v.0)
    };
    let squares: f64 = values.iter().map(|(d, area)| d * d * area).sum();
    Some(ResidualSummary {
        median: quantile(0.5),
        rms: (squares / total).sqrt(),
        p95: quantile(0.95),
    })
}

pub(super) struct Hold {
    values: [f64; 6],
    vectors: [[f64; 6]; 6],
    weak_twists: Vec<[f64; 6]>,
    pub centre: DVec3,
}

/// Information matrix of `shared` about its centroid; `None` when the region is degenerate.
pub(super) fn hold(shared: &[Hit]) -> Option<Hold> {
    let (mut centre, mut total) = (DVec3::ZERO, 0.0);
    for s in shared {
        total += s.area;
        centre += (s.at - centre) * (s.area / total);
    }
    if !positive(total) {
        return None;
    }
    let radius = (shared
        .iter()
        .map(|s| s.area * s.at.distance_squared(centre))
        .sum::<f64>()
        / total)
        .sqrt();
    if !positive(radius - MIN_RADIUS_MM) {
        return None;
    }
    let mut matrix = [[0f64; 6]; 6];
    for s in shared {
        let torque = (s.at - centre).cross(s.normal) / radius;
        let row = [
            torque.x, torque.y, torque.z, s.normal.x, s.normal.y, s.normal.z,
        ];
        for (i, line) in matrix.iter_mut().enumerate() {
            for (k, value) in line.iter_mut().enumerate() {
                *value += s.area / total * row[i] * row[k];
            }
        }
    }
    if matrix.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    let (values, vectors) = eigen(matrix);
    let values = values.map(|v| v.max(0.0));
    let weak = vectors
        .iter()
        .zip(values)
        .filter(|(_, value)| *value <= values[5] * WEAK_SHARE)
        .map(|(vector, _)| *vector)
        .collect();
    Some(Hold {
        values,
        vectors,
        weak_twists: weak,
        centre,
    })
}

/// Signed share of the moving RMS radius that fits the moving surface near `pose`, positive
/// to grow; `None` when pairs or radius are too small or no solve succeeds.
pub(super) fn size_trend<T: Target>(
    probes: &[Probe],
    target: &T,
    pose: Rigid,
    reach: f64,
    meet: Meet,
) -> Option<f64> {
    let rows = pairs(probes, target, pose, reach, meet);
    let (mut centre, mut total, mut count) = (DVec3::ZERO, 0.0, 0usize);
    for (at, _, _, weight) in rows.iter().flatten() {
        total += weight;
        centre += (*at - centre) * (weight / total);
        count += 1;
    }
    if count < SIZE_PAIRS {
        return None;
    }
    let radius = (rows
        .iter()
        .flatten()
        .map(|(at, _, _, weight)| weight * at.distance_squared(centre))
        .sum::<f64>()
        / total)
        .sqrt();
    if !positive(radius - MIN_RADIUS_MM) {
        return None;
    }
    let (mut matrix, mut right) = ([[0f64; 7]; 7], [0f64; 7]);
    for (at, normal, offset, weight) in rows.iter().flatten() {
        let arm = (*at - centre) / radius;
        let torque = arm.cross(*normal);
        let row = [
            torque.x,
            torque.y,
            torque.z,
            normal.x,
            normal.y,
            normal.z,
            arm.dot(*normal),
        ];
        for (i, line) in matrix.iter_mut().enumerate() {
            right[i] -= weight / total * row[i] * offset;
            for (k, value) in line.iter_mut().enumerate() {
                *value += weight / total * row[i] * row[k];
            }
        }
    }
    solve_symmetric(&matrix, &right).map(|found| found[6] / radius)
}

/// Largest center drift in millimeters and turn in degrees when each non-empty eighth of
/// `probes` is left out of seating.
pub(super) fn left_out_drift<T: Target>(
    probes: &[Probe],
    target: &T,
    pose: Rigid,
    centre: DVec3,
    schedule: &Schedule<'_>,
) -> Option<[f64; 2]> {
    if probes.is_empty() {
        return None;
    }
    let part = |probe: &Probe| {
        let offset = pose.apply(probe.position) - centre;
        usize::from(offset.x >= 0.0)
            | (usize::from(offset.y >= 0.0) << 1)
            | (usize::from(offset.z >= 0.0) << 2)
    };
    let home = pose.inverse().apply(centre);
    let mut drift = [0f64; 2];
    for left_out in 0..8 {
        let rest: Vec<Probe> = probes
            .iter()
            .filter(|probe| part(probe) != left_out)
            .copied()
            .collect();
        if rest.len() == probes.len() {
            continue;
        }
        let again = seat(&rest, target, pose, schedule);
        if !matches!(
            again.termination,
            RefinementTermination::StepSmall | RefinementTermination::IterationLimit
        ) {
            return None;
        }
        let turn = (again.pose.rotation * pose.rotation.conjugate())
            .to_axis_angle()
            .1;
        drift[0] = drift[0].max(again.pose.apply(home).distance(centre));
        drift[1] = drift[1].max(turn.to_degrees().abs());
    }
    Some(drift)
}

/// Join both directions into the evidence of one pose; `areas` are moving then fixed, and
/// information metrics use `forward` only.
pub(super) fn combine_readings(
    forward: &Reading,
    backward: &Reading,
    areas: [f64; 2],
) -> CandidateEvidence {
    if !(positive(areas[0]) && positive(areas[1])) {
        return CandidateEvidence {
            eligible_area_mm2: Metric::Measured(areas),
            ..CandidateEvidence::default()
        };
    }
    let mut evidence = CandidateEvidence {
        eligible_area_mm2: Metric::Measured(areas),
        coverage_02: Metric::Measured([
            (forward.seated / areas[0]).min(1.0),
            (backward.seated / areas[1]).min(1.0),
        ]),
        coverage_05: Metric::Measured([
            (forward.common / areas[0]).min(1.0),
            (backward.common / areas[1]).min(1.0),
        ]),
        score: Metric::Measured(forward.score + backward.score),
        ..CandidateEvidence::default()
    };
    let common = forward.common.min(backward.common);
    let smaller = areas[0].min(areas[1]);
    evidence.common_area_mm2 = Metric::Measured(common);
    evidence.overlap_smaller = Metric::Measured((common / smaller).min(1.0));
    evidence.effective_cells = Metric::Measured(forward.cells.min(backward.cells));
    let both = || {
        forward
            .correspondences
            .iter()
            .chain(&backward.correspondences)
    };
    let missing = Metric::Missing(MissingReason::NoSupport);
    evidence.euclidean_mm = residual_summary(both()).map_or(missing, Metric::Measured);
    let (near, shared) = (
        forward.near + backward.near,
        forward.common + backward.common,
    );
    if near > 0.0 {
        evidence.orientation_fraction = Metric::Measured(shared / near);
    }
    if shared > 0.0 {
        evidence.inlier_ratio = Metric::Measured((forward.seated + backward.seated) / shared);
        evidence.reciprocal_fraction =
            Metric::Measured(common / forward.common.max(backward.common));
    }
    let rms =
        |trained: bool| residual_summary(both().filter(|s| s.trained == trained)).map(|s| s.rms);
    if let (Some(training), Some(holdout)) = (rms(true), rms(false)) {
        evidence.holdout_ratio = Metric::Measured(holdout / training.max(0.02));
        evidence.holdout = PassStatus::Complete;
    }
    if let Some(held) = hold(&forward.correspondences) {
        evidence.info_eigenvalues = Metric::Measured(held.values);
        evidence.info_eigenvectors = Metric::Measured(held.vectors);
        evidence.weak_twists = held.weak_twists;
    } else {
        evidence.info_eigenvalues = Metric::Missing(MissingReason::Degenerate);
        evidence.info_eigenvectors = Metric::Missing(MissingReason::Degenerate);
    }
    evidence
}

#[cfg(test)]
mod tests {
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
}
