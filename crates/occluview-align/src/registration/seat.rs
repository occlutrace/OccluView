//! Seating a moving surface on a fixed one from a nearby start.

use glam::DVec3;
use rayon::prelude::*;

use occluview_geometry::surface::{GeometryControl, QueryOutcome, SurfaceQueryScratch};

use super::cloud::Cloud;
use super::solve::{PlaneSystem, WeightedCentroid};
use crate::{RefinementTermination, Rigid, SurfaceIndex};

const SETTLED_MM: f64 = 2e-4;

const MIN_PAIRS: usize = 12;

#[derive(Clone, Copy, Debug)]
pub(super) struct Probe {
    pub position: DVec3,
    pub normal: DVec3,
    pub area: f64,
}

pub(super) trait Target: Sync {
    type Scratch;
    fn scratch(&self) -> Self::Scratch;
    /// Nearest point at or within `reach` and its outward normal; `None` when no complete hit
    /// is within `reach` or on the open border.
    fn nearest(
        &self,
        scratch: &mut Self::Scratch,
        position: DVec3,
        reach: f64,
    ) -> Option<(DVec3, DVec3)>;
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
    fn nearest(&self, (): &mut (), position: DVec3, reach: f64) -> Option<(DVec3, DVec3)> {
        let (ordinal, _) = Cloud::nearest(self, position, reach)?;
        let point = &self.points[ordinal as usize];
        Some((point.position, point.normal))
    }
    fn distance(&self, (): &mut (), position: DVec3, reach: f64) -> Option<(f64, DVec3)> {
        let (ordinal, offset) = self.surface_distance(position, reach)?;
        Some((offset, self.points[ordinal as usize].normal))
    }
}

pub(super) struct Exact<'a> {
    pub index: &'a SurfaceIndex,
    pub control: &'a GeometryControl,
}

impl Target for Exact<'_> {
    type Scratch = Option<SurfaceQueryScratch>;
    fn scratch(&self) -> Self::Scratch {
        SurfaceQueryScratch::new(self.control).ok()
    }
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
    /// 1 when the surfaces meet facing the same way, -1 when they meet facing opposite ways.
    pub sign: f64,
    /// Smallest accepted `sign` times the cosine between the normals.
    pub facing: f64,
}

impl Meet {
    pub(super) fn allows(self, moving: DVec3, fixed: DVec3) -> bool {
        moving.dot(fixed) * self.sign >= self.facing
    }
}

pub(super) struct Schedule<'a> {
    pub meet: Meet,
    pub reaches: &'a [f64],
    pub rounds: u32,
    /// Polled before and after pairing each round; `Some` ends seating with that reason.
    pub stop: &'a (dyn Fn() -> Option<RefinementTermination> + Sync),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Seated {
    pub pose: Rigid,
    pub rounds: u32,
    pub termination: RefinementTermination,
}

/// Probe under a pose: position, target normal, offset in millimeters, and Tukey weight.
type Pair = (DVec3, DVec3, f64, f64);

pub(super) fn tukey_weight(area: f64, ratio: f64) -> f64 {
    area * (1. - ratio * ratio).max(0.).powi(2)
}

/// Pair each probe with the target under `pose`; unmatched or rejected probes yield `None`
/// and weight is Tukey at `offset / reach`.
pub(super) fn pairs<T: Target>(
    probes: &[Probe],
    target: &T,
    pose: Rigid,
    reach: f64,
    meet: Meet,
) -> Vec<Option<Pair>> {
    probes
        .par_iter()
        .with_min_len(crate::MIN_QUERIES_PER_TASK)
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

struct Round {
    system: PlaneSystem,
    pairs: usize,
    pivot: DVec3,
    spread: f64,
}

impl Round {
    fn from_pairs(found: &[Option<Pair>]) -> Self {
        let (mut centroid, mut pairs) = (WeightedCentroid::default(), 0usize);
        for (at, _, _, weight) in found.iter().flatten() {
            centroid.add(*weight, *at);
            pairs += 1;
        }
        let mut system = PlaneSystem::new(centroid.point);
        let mut spread = 0.;
        for (at, normal, offset, weight) in found.iter().flatten() {
            system.add(*at, *normal, *offset, *weight);
            spread += weight * at.distance_squared(centroid.point);
        }
        Self {
            system,
            pairs,
            pivot: centroid.point,
            spread: if centroid.total > 0. {
                spread / centroid.total
            } else {
                0.
            },
        }
    }
}

/// Tukey-weighted area of `probes` reaching `target` under `pose` and facing as `meet` asks,
/// in square millimeters; zero when none reach.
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
        .with_min_len(crate::MIN_QUERIES_PER_TASK)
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

/// Seat `probes` on `target` from `start`; reaches run in order up to `schedule.rounds`
/// rounds, ending below `SETTLED_MM` or on a stop.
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
mod tests;
