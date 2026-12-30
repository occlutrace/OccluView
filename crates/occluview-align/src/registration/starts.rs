//! Search start motions: the ones given and the ones the two surfaces suggest.

use glam::{DMat3, DQuat, DVec3};

use super::cloud::Cloud;
use super::consensus::{Hypothesis, Pairing, consensus};
use super::descriptor::{Descriptor, describe};
use super::matching::match_descriptions;
use super::seat::Probe;
use super::solve::{WeightedCentroid, eigen};
use crate::{
    AlignmentInput, FitBounds, FitRejection, MeshInput, RefinementTermination, Rigid, SeedOrigin,
};

const DESCRIBE_SPACINGS: [f64; 2] = [3.5, 7.];

const ASKED_PER_SIDE: usize = 4_000;

const MATCH_LIMIT: usize = 6_000;

const MOTION_LIMIT: usize = 12;

const COMPARED: usize = 512;

#[derive(Clone, Copy, Debug)]
pub(super) struct Start {
    pub pose: Rigid,
    pub origin: SeedOrigin,
    pub proposal: u32,
    /// 1 when the surfaces meet facing the same way, -1 when opposite.
    pub sign: f64,
    given: bool,
    /// Tukey-weighted probe area both ways, in square millimeters.
    pub support: f64,
    pub termination: RefinementTermination,
}

#[derive(Default)]
pub(super) struct Starts(pub Vec<Start>);

impl Starts {
    pub(super) fn add(&mut self, pose: Rigid, origin: SeedOrigin, sign: f64) {
        let proposal = self.next_proposal(origin);
        self.0.push(Start {
            pose,
            origin,
            proposal,
            sign,
            given: matches!(origin, SeedOrigin::Start | SeedOrigin::Landmarks),
            support: 0.,
            termination: RefinementTermination::NotStarted,
        });
    }

    pub(super) fn next_proposal(&self, origin: SeedOrigin) -> u32 {
        let count = self.0.iter().filter(|start| start.origin == origin).count();
        u32::try_from(count).unwrap_or(u32::MAX)
    }
}

/// RMS displacement of at most `COMPARED` evenly spaced probes; zero when `probes` is empty.
pub(super) fn apart(first: &Rigid, second: &Rigid, probes: &[Probe]) -> f64 {
    let stride = probes.len().div_ceil(COMPARED).max(1);
    let (mut sum, mut count) = (0., 0.);
    for probe in probes.iter().step_by(stride) {
        sum += first
            .apply(probe.position)
            .distance_squared(second.apply(probe.position));
        count += 1.;
    }
    if count > 0. { (sum / count).sqrt() } else { 0. }
}

/// Keep the best-supported `most` starts plus non-twin `given` starts; returns the best
/// support among distinct starts dropped by the cap; `same` is the minimum same-sign spacing.
pub(super) fn shortlist(starts: &mut Vec<Start>, probes: &[Probe], same: f64, most: usize) -> f64 {
    starts.sort_by(|a, b| {
        b.support
            .total_cmp(&a.support)
            .then((a.origin as u8).cmp(&(b.origin as u8)))
            .then(a.proposal.cmp(&b.proposal))
    });
    let mut kept: Vec<Start> = Vec::new();
    let mut dropped = 0f64;
    for start in starts.iter() {
        let twin = kept.iter().any(|other| {
            other.sign.to_bits() == start.sign.to_bits()
                && apart(&other.pose, &start.pose, probes) < same
        });
        if twin {
            continue;
        }
        if kept.len() < most || start.given {
            kept.push(*start);
        } else {
            dropped = dropped.max(start.support);
        }
    }
    *starts = kept;
    dropped
}

/// Poses turning `moving`'s principal axes onto `fixed`'s, centered.
pub(super) fn principal(moving: &Cloud, fixed: &Cloud) -> Vec<Rigid> {
    let frame = |cloud: &Cloud| {
        let mut centroid = WeightedCentroid::default();
        for point in &cloud.points {
            centroid.add(point.area, point.position);
        }
        let mut spread = [[0f64; 3]; 3];
        for point in &cloud.points {
            let offset = (point.position - centroid.point).to_array();
            for (i, row) in spread.iter_mut().enumerate() {
                for (k, value) in row.iter_mut().enumerate() {
                    *value += point.area * offset[i] * offset[k];
                }
            }
        }
        let (_, vectors) = eigen(spread);
        let (long, middle) = (DVec3::from_array(vectors[2]), DVec3::from_array(vectors[1]));
        (
            centroid.point,
            DMat3::from_cols(long, middle, long.cross(middle)),
        )
    };
    let ((from, moving_axes), (to, fixed_axes)) = (frame(moving), frame(fixed));
    [
        DVec3::new(1., 1., 1.),
        DVec3::new(1., -1., -1.),
        DVec3::new(-1., 1., -1.),
        DVec3::new(-1., -1., 1.),
    ]
    .into_iter()
    .filter_map(|flip| {
        let turned = fixed_axes * DMat3::from_diagonal(flip) * moving_axes.transpose();
        let rotation = DQuat::from_mat3(&turned);
        let pose = Rigid::new(rotation, to - rotation * from);
        pose.is_finite().then_some(pose)
    })
    .collect()
}

pub(super) struct Described<'a> {
    cloud: &'a Cloud,
    descriptions: Vec<Descriptor>,
}

impl<'a> Described<'a> {
    pub(super) fn new(cloud: &'a Cloud, sign: f64) -> Self {
        let radii = DESCRIBE_SPACINGS.map(|spacings| spacings * cloud.spacing);
        Self {
            cloud,
            descriptions: describe(cloud, sign, radii),
        }
    }
}

/// Motions where look-alike places agree; empty when `stop` fires before consensus.
pub(super) fn look_alike(
    moving: &Cloud,
    fixed: &Described<'_>,
    sign: f64,
    stop: &(dyn Fn() -> bool + Sync),
) -> Vec<Hypothesis> {
    // Only the moving normals are flipped, so `fixed` must be described with sign 1.
    let moving = Described::new(moving, sign);
    if stop() {
        return Vec::new();
    }
    let matches = match_descriptions(
        &moving.descriptions,
        &fixed.descriptions,
        ASKED_PER_SIDE,
        MATCH_LIMIT,
    );
    let pairs: Vec<Pairing> = matches
        .iter()
        .map(|found| {
            let (from, to) = (
                &moving.cloud.points[found.moving as usize],
                &fixed.cloud.points[found.fixed as usize],
            );
            Pairing {
                moving: from.position,
                moving_normal: from.normal * sign,
                fixed: to.position,
                fixed_normal: to.normal,
            }
        })
        .collect();
    if stop() {
        return Vec::new();
    }
    consensus(&pairs, fixed.cloud.spacing, MOTION_LIMIT, stop)
}

/// The operator's landmarks as a motion; `None` when empty, `Some(Err)` when the fit refuses them.
pub(super) fn landmark(
    input: &AlignmentInput<'_>,
    origin: DVec3,
    moving: &Cloud,
    fixed: &Cloud,
) -> Option<Result<Rigid, FitRejection>> {
    if input.landmarks.is_empty() {
        return None;
    }
    let place =
        |mesh: &MeshInput<'_>, point: DVec3| mesh.world_from_local.transform_point3(point) - origin;
    let facing = |mesh: &MeshInput<'_>, normal: DVec3| {
        (mesh.world_from_local.matrix3.inverse().transpose() * normal).normalize_or_zero()
    };
    let from: Vec<DVec3> = input
        .landmarks
        .iter()
        .map(|pair| place(&input.moving, pair.moving_local))
        .collect();
    let to: Vec<DVec3> = input
        .landmarks
        .iter()
        .map(|pair| place(&input.fixed, pair.fixed_local))
        .collect();
    let normals: Option<(Vec<DVec3>, Vec<DVec3>)> = input
        .landmarks
        .iter()
        .map(|pair| {
            pair.normals_local
                .map(|[moving, fixed]| (facing(&input.moving, moving), facing(&input.fixed, fixed)))
        })
        .collect::<Option<Vec<_>>>()
        .map(|both| both.into_iter().unzip());
    let extent = |cloud: &Cloud| {
        let (min, max) = cloud.bounds();
        (min.midpoint(max), (max - min).length())
    };
    let ((moving_center, moving_extent), (fixed_center, fixed_extent)) =
        (extent(moving), extent(fixed));
    Some(
        crate::fit_pairs(
            &from,
            &to,
            normals
                .as_ref()
                .map(|(moving, fixed)| (moving.as_slice(), fixed.as_slice())),
            &FitBounds {
                moving_center,
                moving_extent,
                fixed_center,
                fixed_extent,
            },
        )
        .map(|fit| fit.rigid),
    )
}

#[cfg(test)]
mod tests;
