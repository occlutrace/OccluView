//! Seating a moving surface on a fixed one from a nearby start.
//! Each reach runs point-to-plane rounds with Tukey-weighted correspondences.

use glam::DVec3;
use rayon::prelude::*;

use occluview_geometry::surface::{GeometryControl, QueryOutcome, SurfaceQueryScratch};

use super::cloud::Cloud;
use super::solve::PlaneSystem;
use crate::{RefinementTermination, Rigid, SurfaceIndex};

/// A step whose turn at one RMS radius plus pivot shift is below this, in
/// millimeters, ends the current reach.
const SETTLED_MM: f64 = 2e-4;

/// Fewer weighted pairs than this do not determine a motion.
const MIN_PAIRS: usize = 12;

/// A surface sample with its outward normal and the area it stands for.
#[derive(Clone, Copy, Debug)]
pub(super) struct Probe {
    /// Position in the work frame, in millimeters.
    pub position: DVec3,
    /// Unit outward normal.
    pub normal: DVec3,
    /// Area this sample stands for, in square millimeters.
    pub area: f64,
}

/// A surface that can be queried under a pose.
pub(super) trait Target: Sync {
    /// Per-thread query state.
    type Scratch;
    /// Fresh query state for the current thread.
    fn scratch(&self) -> Self::Scratch;
    /// Nearest point within `reach` and its outward normal.
    ///
    /// `None` when no complete hit is within `reach`, on the open border of an
    /// indexed surface, or when the scratch state is unavailable or the query was
    /// interrupted.
    fn nearest(
        &self,
        scratch: &mut Self::Scratch,
        position: DVec3,
        reach: f64,
    ) -> Option<(DVec3, DVec3)>;
    /// Non-negative standoff within `reach` and the outward normal at the hit.
    ///
    /// `Cloud` measures to the nearest representative's tangent plane; `Exact`
    /// measures the Euclidean distance to the nearest surface point.
    fn distance(
        &self,
        scratch: &mut Self::Scratch,
        position: DVec3,
        reach: f64,
    ) -> Option<(f64, DVec3)>;
}

impl Target for Cloud {
    type Scratch = ();
    fn scratch(&self) {}
    /// Nearest representative within `reach`.
    fn nearest(&self, (): &mut (), position: DVec3, reach: f64) -> Option<(DVec3, DVec3)> {
        let (ordinal, _) = Cloud::nearest(self, position, reach)?;
        let point = &self.points[ordinal as usize];
        Some((point.position, point.normal))
    }
    /// Distance to the representative's tangent plane, or `None` more than 1.5
    /// spacings beside the patch or past `reach`.
    fn distance(&self, (): &mut (), position: DVec3, reach: f64) -> Option<(f64, DVec3)> {
        let (ordinal, offset) = self.surface_distance(position, reach)?;
        Some((offset, self.points[ordinal as usize].normal))
    }
}

/// Source triangles; a nearest point on the open border is no counterpart.
pub(super) struct Exact<'a> {
    pub index: &'a SurfaceIndex,
    pub control: &'a GeometryControl,
}

impl Target for Exact<'_> {
    type Scratch = Option<SurfaceQueryScratch>;
    fn scratch(&self) -> Self::Scratch {
        SurfaceQueryScratch::new(self.control).ok()
    }
    /// Nearest surface point within `reach`, or `None` on the open border.
    fn nearest(
        &self,
        scratch: &mut Self::Scratch,
        position: DVec3,
        reach: f64,
    ) -> Option<(DVec3, DVec3)> {
        match self
            .index
            .nearest_with_scratch(position, reach, scratch.as_mut()?)
        {
            QueryOutcome::Complete(Some(hit)) if !hit.on_border => Some((hit.point, hit.normal)),
            _ => None,
        }
    }
    /// Euclidean distance to the nearest surface point.
    fn distance(
        &self,
        scratch: &mut Self::Scratch,
        position: DVec3,
        reach: f64,
    ) -> Option<(f64, DVec3)> {
        let (point, normal) = self.nearest(scratch, position, reach)?;
        Some((point.distance(position), normal))
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Meet {
    /// -1 when the surfaces meet facing opposite ways.
    pub sign: f64,
    /// Smallest accepted value of `sign` times the cosine between the moving and
    /// target normals.
    pub facing: f64,
}

impl Meet {
    /// Whether `sign` times the cosine between the moving and target normals is at
    /// least `facing`.
    pub(super) fn allows(self, moving: DVec3, fixed: DVec3) -> bool {
        moving.dot(fixed) * self.sign >= self.facing
    }
}

/// Plan of one seating: `rounds` rounds at each reach in order. `stop` is
/// checked before each round and again after its pairing, where a stop discards
/// the round.
pub(super) struct Schedule<'a> {
    pub meet: Meet,
    /// Reaches in millimeters, applied in order.
    pub reaches: &'a [f64],
    /// Rounds per reach.
    pub rounds: u32,
    /// Returns the stop that ends seating.
    pub stop: &'a (dyn Fn() -> Option<RefinementTermination> + Sync),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Seated {
    /// Pose after the last completed round, or the start when no round ran.
    pub pose: Rigid,
    /// Completed rounds across all reaches.
    pub rounds: u32,
    /// Why seating ended.
    pub termination: RefinementTermination,
}

/// Probe under a pose: position, surface normal, offset along it, weight.
type Pair = (DVec3, DVec3, f64, f64);

/// Tukey biweight of `area` at `ratio` of the cutoff distance.
pub(super) fn tukey_weight(area: f64, ratio: f64) -> f64 {
    area * (1. - ratio * ratio).max(0.).powi(2)
}

/// Pair every probe with the target under `pose`, in probe order.
/// Weight is area, falling to nothing at `reach` (Tukey's biweight).
pub(super) fn pairs<T: Target>(
    probes: &[Probe],
    target: &T,
    pose: Rigid,
    reach: f64,
    meet: Meet,
) -> Vec<Option<Pair>> {
    probes
        .par_iter()
        .map_init(
            || target.scratch(),
            |scratch, probe| {
                let at = pose.apply(probe.position);
                let (point, normal) = target.nearest(scratch, at, reach)?;
                if !meet.allows(pose.rotation * probe.normal, normal) {
                    return None;
                }
                let offset = (at - point).dot(normal);
                let ratio = offset / reach;
                let weight = tukey_weight(probe.area, ratio);
                (weight > 0.).then_some((at, normal, offset, weight))
            },
        )
        .collect()
}

/// One round's normal equations and the radius its turn is measured at.
struct Round {
    system: PlaneSystem,
    pairs: usize,
    pivot: DVec3,
    /// Weighted mean squared distance of the pairs from `pivot`.
    spread: f64,
}

impl Round {
    /// Build the normal equations and the turn radius from paired probes.
    fn from_pairs(found: &[Option<Pair>]) -> Self {
        let (mut pivot, mut total, mut pairs) = (DVec3::ZERO, 0., 0usize);
        for (at, _, _, weight) in found.iter().flatten() {
            total += weight;
            pivot += (*at - pivot) * (weight / total);
            pairs += 1;
        }
        let mut system = PlaneSystem::new(pivot);
        let mut spread = 0.;
        for (at, normal, offset, weight) in found.iter().flatten() {
            system.add(*at, *normal, *offset, *weight);
            spread += weight * at.distance_squared(pivot);
        }
        Self {
            system,
            pairs,
            pivot,
            spread: if total > 0. { spread / total } else { 0. },
        }
    }
}

/// Area of `probes` on `target` under `pose`, weighted down to nothing at
/// `reach`; zero when no probe reaches.
pub(super) fn support<T: Target>(
    probes: &[Probe],
    target: &T,
    pose: Rigid,
    reach: f64,
    meet: Meet,
) -> f64 {
    // Collect first so the sum order is independent of thread scheduling.
    let parts: Vec<f64> = probes
        .par_iter()
        .map_init(
            || target.scratch(),
            |scratch, probe| {
                let at = pose.apply(probe.position);
                let Some((distance, normal)) = target.distance(scratch, at, reach) else {
                    return 0.;
                };
                if !meet.allows(pose.rotation * probe.normal, normal) {
                    return 0.;
                }
                let ratio = distance / reach;
                tukey_weight(probe.area, ratio)
            },
        )
        .collect();
    parts.iter().sum()
}

/// Seat `probes` on `target` from `start`.
///
/// Runs `schedule.rounds` rounds at each reach in order and ends a reach when a
/// step falls below [`SETTLED_MM`]. A stop request ends seating and leaves the last
/// pose in place.
pub(super) fn seat<T: Target>(
    probes: &[Probe],
    target: &T,
    start: Rigid,
    schedule: &Schedule<'_>,
) -> Seated {
    let mut seated = Seated {
        pose: start,
        rounds: 0,
        termination: RefinementTermination::NotStarted,
    };
    for &reach in schedule.reaches {
        seated.termination = RefinementTermination::IterationLimit;
        for _ in 0..schedule.rounds {
            match advance(probes, target, seated.pose, reach, schedule) {
                Ok((pose, moved)) => {
                    seated.pose = pose;
                    seated.rounds += 1;
                    if moved < SETTLED_MM {
                        seated.termination = RefinementTermination::StepSmall;
                        break;
                    }
                }
                Err(ended) => {
                    seated.termination = ended;
                    return seated;
                }
            }
        }
    }
    seated
}

/// One round: the next pose and how far the surface moved, or why it stopped.
fn advance<T: Target>(
    probes: &[Probe],
    target: &T,
    pose: Rigid,
    reach: f64,
    schedule: &Schedule<'_>,
) -> Result<(Rigid, f64), RefinementTermination> {
    if let Some(ended) = (schedule.stop)() {
        return Err(ended);
    }
    let found = Round::from_pairs(&pairs(probes, target, pose, reach, schedule.meet));
    // A stop requested during pairing discards the completed pairs.
    if let Some(ended) = (schedule.stop)() {
        return Err(ended);
    }
    if found.pairs < MIN_PAIRS {
        return Err(RefinementTermination::NoCorrespondences);
    }
    let motion = found.system.step().ok_or(RefinementTermination::Singular)?;
    let next = motion.compose(&pose);
    if !next.is_finite() {
        return Err(RefinementTermination::NumericalTrialRejected);
    }
    let (_, angle) = motion.rotation.to_axis_angle();
    let moved = angle.abs() * found.spread.sqrt() + motion.apply(found.pivot).distance(found.pivot);
    Ok((next, moved))
}

#[cfg(test)]
mod tests {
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
        let stop = || {
            (asked.fetch_add(1, Ordering::Relaxed) > 0).then_some(RefinementTermination::Cancelled)
        };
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
}
