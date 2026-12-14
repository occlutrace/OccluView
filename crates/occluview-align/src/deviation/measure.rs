//! Per-vertex nearest-surface measurement and sign assignment.

use glam::DVec3;
use rayon::prelude::*;

use occluview_geometry::surface::{
    CancelFlag, QueryOutcome, Soup, SurfaceHit, SurfaceIndex, SurfaceQueryScratch,
};

use super::{DeviationMap, DeviationSettings, Orientation, Validity};
use crate::sample::{surface_query_control, vertex_at};
use crate::Rigid;

/// Shortest usable mapped normal; below it the hit reads [`Validity::DegenerateNormal`].
const MIN_NORMAL_LENGTH: f64 = 1e-9;

/// Minimum absolute cosine between offset and pseudonormal for a rim hit to count as over the rim; 0.966 is about 15 degrees.
const MIN_BORDER_ALIGNMENT: f64 = 0.966;

/// Measure every moving vertex against the fixed surface in its frame; `pose` maps moving vertices there.
/// A vertex is [`Validity::Measured`] when a fixed triangle lies within the inclusive
/// `settings.influence_radius_mm`, it is not excluded, and the boundary and finiteness rules pass;
/// otherwise `signed_mm` keeps `0.0`, `validity` gives the cause, and cancellation or interruption yields [`Validity::OutOfReach`].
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
    let measured: Vec<(f32, Validity)> = (0..count)
        .into_par_iter()
        .map_init(
            || SurfaceQueryScratch::new(&query_control).ok(),
            |scratch, vertex| {
                if cancel.is_cancelled() {
                    return (0.0, Validity::OutOfReach);
                }
                measure_vertex(moving, fixed, pose, settings, vertex, scratch.as_mut())
            },
        )
        .collect();

    let mut signed_mm = Vec::with_capacity(count);
    let mut validity = Vec::with_capacity(count);
    for (value, state) in measured {
        signed_mm.push(value);
        validity.push(state);
    }
    DeviationMap {
        signed_mm,
        validity,
    }
}

#[allow(clippy::cast_possible_truncation)]
fn measure_vertex(
    moving: Soup<'_>,
    fixed: &SurfaceIndex,
    pose: Rigid,
    settings: &DeviationSettings,
    vertex: usize,
    scratch: Option<&mut SurfaceQueryScratch>,
) -> (f32, Validity) {
    if moving.is_excluded(vertex) {
        return (0.0, Validity::Excluded);
    }
    let Some(local) = vertex_at(moving.positions, vertex) else {
        return (0.0, Validity::NonFinite);
    };
    let point = pose.apply(local);
    let hit = match measured_hit_with_scratch(fixed, point, settings.influence_radius_mm, scratch) {
        Ok(hit) => hit,
        Err(validity) => return (0.0, validity),
    };
    let offset = point - hit.point;
    let distance = offset.length();
    let signed = match settings.orientation {
        Orientation::Ignored => distance,
        Orientation::Match => signed_along(offset, hit.pseudo_normal, distance),
        Orientation::Inverted => -signed_along(offset, hit.pseudo_normal, distance),
    };
    (signed as f32, Validity::Measured)
}

/// Nearest fixed hit for `point` within `radius_mm` (inclusive); rejects a short normal, an
/// out-of-`f32` distance, and an unaligned rim hit. Interrupted returns [`Validity::OutOfReach`].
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
