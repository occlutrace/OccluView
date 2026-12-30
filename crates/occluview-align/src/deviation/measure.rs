//! Per-vertex nearest-surface measurement and sign assignment.

use glam::DVec3;
use rayon::prelude::*;

use occluview_geometry::surface::{
    CancelFlag, QueryOutcome, Soup, SurfaceHit, SurfaceIndex, SurfaceQueryScratch,
};

use super::{DeviationMap, DeviationSettings, Orientation, Validity};
use crate::Rigid;
use crate::sample::{surface_query_control, vertex_at};

const MIN_NORMAL_LENGTH: f64 = 1e-9;

/// Minimum absolute cosine between offset and pseudonormal for a rim hit to count as over the rim.
const MIN_BORDER_ALIGNMENT: f64 = 0.966;

struct MeasurePass<'a> {
    moving: Soup<'a>,
    fixed: &'a SurfaceIndex,
    pose: Rigid,
    settings: &'a DeviationSettings,
}

/// Measure every moving vertex in the fixed surface's frame; `pose` maps moving vertices there.
/// Invalid or out-of-range vertices keep `signed_mm` 0.0; cancellation yields
/// `Validity::OutOfReach`.
#[must_use]
pub fn deviation(
    moving: Soup<'_>,
    fixed: &SurfaceIndex,
    pose: Rigid,
    settings: &DeviationSettings,
    cancel: &CancelFlag,
) -> DeviationMap {
    let count = moving.vertex_count();
    let query_control = surface_query_control(cancel);
    let pass = MeasurePass {
        moving,
        fixed,
        pose,
        settings,
    };
    let first = first_at_same_position(moving);
    let distinct: Vec<usize> = (0..count)
        .filter(|&vertex| first[vertex] as usize == vertex)
        .collect();
    let answers: Vec<(f32, Validity)> = distinct
        .par_iter()
        .with_min_len(crate::MIN_QUERIES_PER_TASK)
        .map_init(
            || SurfaceQueryScratch::new(&query_control).ok(),
            |scratch, &vertex| {
                if cancel.is_cancelled() {
                    return (0.0, Validity::OutOfReach);
                }
                measure_vertex(&pass, vertex, scratch.as_mut())
            },
        )
        .collect();

    let mut signed_mm = vec![0.0; count];
    let mut validity = vec![Validity::OutOfReach; count];
    for (&vertex, (value, state)) in distinct.iter().zip(answers) {
        signed_mm[vertex] = value;
        validity[vertex] = state;
    }
    for (vertex, &source) in first.iter().enumerate() {
        signed_mm[vertex] = signed_mm[source as usize];
        validity[vertex] = validity[source as usize];
    }
    DeviationMap {
        signed_mm,
        validity,
    }
}

/// For every vertex, the first vertex at exactly the same position. A file without shared
/// vertices names each point about six times, and one surface query answers them all.
/// Excluded vertices keep their own entry, so an exclusion never spreads to a twin.
fn first_at_same_position(moving: Soup<'_>) -> Vec<u32> {
    let count = u32::try_from(moving.vertex_count()).unwrap_or(u32::MAX);
    let mut order: Vec<([u32; 3], u32)> = (0..count)
        .into_par_iter()
        .filter_map(|vertex| {
            let index = vertex as usize;
            if moving.is_excluded(index) {
                return None;
            }
            let point = moving.positions.get(index * 3..index * 3 + 3)?;
            Some(([point[0], point[1], point[2]].map(f32::to_bits), vertex))
        })
        .collect();
    order.par_sort_unstable();
    let mut first: Vec<u32> = (0..count).collect();
    for run in order.chunk_by(|left, right| left.0 == right.0) {
        for &(_, vertex) in run {
            first[vertex as usize] = run[0].1;
        }
    }
    first
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "signed distance is checked against the f32 range before narrowing"
)]
fn measure_vertex(
    pass: &MeasurePass<'_>,
    vertex: usize,
    scratch: Option<&mut SurfaceQueryScratch>,
) -> (f32, Validity) {
    if pass.moving.is_excluded(vertex) {
        return (0.0, Validity::Excluded);
    }
    let Some(local) = vertex_at(pass.moving.positions, vertex) else {
        return (0.0, Validity::NonFinite);
    };
    let point = pass.pose.apply(local);
    if !point.is_finite() {
        return (0.0, Validity::NonFinite);
    }
    let hit = match measured_hit_with_scratch(
        pass.fixed,
        point,
        pass.settings.influence_radius_mm,
        scratch,
    ) {
        Ok(hit) => hit,
        Err(validity) => return (0.0, validity),
    };
    let offset = point - hit.point;
    let distance = offset.length();
    let signed = match pass.settings.orientation {
        Orientation::Ignored => distance,
        Orientation::Match => signed_along(offset, hit.pseudo_normal, distance),
        Orientation::Inverted => -signed_along(offset, hit.pseudo_normal, distance),
    };
    (signed as f32, Validity::Measured)
}

/// Nearest fixed hit within `radius_mm` (inclusive), or the validity that rejected it;
/// interruptions read as `OutOfReach`.
pub(crate) fn measured_hit_with_scratch(
    fixed: &SurfaceIndex,
    point: DVec3,
    radius_mm: f64,
    scratch: Option<&mut SurfaceQueryScratch>,
) -> Result<SurfaceHit, Validity> {
    let hit = match scratch {
        Some(scratch) => match fixed.nearest_with_scratch(point, radius_mm, scratch) {
            QueryOutcome::Complete(hit) => hit,
            QueryOutcome::Interrupted { .. } => None,
        },
        None => fixed.nearest(point, radius_mm),
    }
    .ok_or(Validity::OutOfReach)?;
    if hit.normal.length() < MIN_NORMAL_LENGTH {
        return Err(Validity::DegenerateNormal);
    }
    let offset = point - hit.point;
    let distance = offset.length();
    if !distance.is_finite() || distance > f64::from(f32::MAX) {
        return Err(Validity::NonFinite);
    }
    // Rim distance is coverage, not deviation, unless the vertex stands over the rim.
    if hit.on_border && offset.dot(hit.pseudo_normal).abs() < distance * MIN_BORDER_ALIGNMENT {
        return Err(Validity::BeyondBorder);
    }
    Ok(hit)
}

fn signed_along(offset: DVec3, normal: DVec3, distance: f64) -> f64 {
    if offset.dot(normal) >= 0.0 {
        distance
    } else {
        -distance
    }
}
