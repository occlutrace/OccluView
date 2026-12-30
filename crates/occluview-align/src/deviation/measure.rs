//! Per-vertex nearest-surface measurement and sign assignment.

use glam::DVec3;
use rayon::prelude::*;

use occluview_geometry::surface::{
    CancelFlag, GeometryStop, KeyGroups, NO_GROUP, QueryOutcome, Soup, SurfaceHit, SurfaceIndex,
    SurfaceQueryScratch,
};

use super::{DeviationMap, DeviationSettings, Orientation, Validity};
use crate::Rigid;
use crate::sample::{surface_query_control, vertex_at};

const MIN_NORMAL_LENGTH: f64 = 1e-9;

struct MeasurePass<'a> {
    moving: Soup<'a>,
    fixed: &'a SurfaceIndex,
    pose: Rigid,
    settings: &'a DeviationSettings,
}

/// The distinct positions of the moving mesh, as the measurement grouped them. The display
/// smoothing welds these instead of every vertex again.
pub struct PointGroups {
    /// The first vertex at every point, ascending.
    pub(crate) first: Vec<u32>,
    /// The point of every vertex.
    pub(crate) point_of: Vec<u32>,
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
    deviation_with_points(moving, fixed, pose, settings, cancel).0
}

/// [`deviation`] with its grouping of the moving mesh, when every vertex has a point.
#[must_use]
pub fn deviation_with_points(
    moving: Soup<'_>,
    fixed: &SurfaceIndex,
    pose: Rigid,
    settings: &DeviationSettings,
    cancel: &CancelFlag,
) -> (DeviationMap, Option<PointGroups>) {
    let count = moving.vertex_count();
    let query_control = surface_query_control(cancel);
    let pass = MeasurePass {
        moving,
        fixed,
        pose,
        settings,
    };
    // A file without shared vertices names each point about six times; one surface query
    // answers them all. Without the grouping every vertex is asked by itself.
    let twins = same_positions(moving, cancel).ok();
    let asked = twins.as_ref().map_or(count, |(first, _)| first.len());
    let answers: Vec<(f32, Validity)> = (0..asked)
        .into_par_iter()
        .with_min_len(crate::MIN_QUERIES_PER_TASK)
        .map_init(
            || SurfaceQueryScratch::new(&query_control).ok(),
            |scratch, ordinal| {
                if cancel.is_cancelled() {
                    return (0.0, Validity::OutOfReach);
                }
                let vertex = twins
                    .as_ref()
                    .map_or(ordinal, |(first, _)| first[ordinal] as usize);
                measure_vertex(&pass, vertex, scratch.as_mut())
            },
        )
        .collect();
    let Some((first, point_of)) = twins else {
        let (signed_mm, validity) = answers.into_iter().unzip();
        let map = DeviationMap {
            signed_mm,
            validity,
        };
        return (map, None);
    };

    let mut signed_mm = Vec::with_capacity(count);
    let mut validity = Vec::with_capacity(count);
    point_of
        .par_iter()
        .map(|&point| {
            if point == NO_GROUP {
                (0.0, excluded(cancel))
            } else {
                answers[point as usize]
            }
        })
        .unzip_into_vecs(&mut signed_mm, &mut validity);
    let map = DeviationMap {
        signed_mm,
        validity,
    };
    // An excluded vertex has no point here, yet the smoothing welds it.
    let whole = !point_of.par_iter().any(|&point| point == NO_GROUP);
    (map, whole.then_some(PointGroups { first, point_of }))
}

/// The first vertex at every distinct position, and the position of every vertex. An excluded
/// vertex has none, so an exclusion never spreads to a twin.
fn same_positions(
    moving: Soup<'_>,
    cancel: &CancelFlag,
) -> Result<(Vec<u32>, Vec<u32>), GeometryStop> {
    let position = |vertex: usize| {
        if moving.is_excluded(vertex) {
            return None;
        }
        let point = moving.positions.get(vertex * 3..vertex * 3 + 3)?;
        Some([point[0], point[1], point[2]].map(f32::to_bits))
    };
    KeyGroups::build(moving.vertex_count(), position, || cancel.is_cancelled())
        .map(KeyGroups::into_first_and_groups)
}

/// State of a masked vertex; a cancelled run leaves every vertex out of reach.
fn excluded(cancel: &CancelFlag) -> Validity {
    if cancel.is_cancelled() {
        Validity::OutOfReach
    } else {
        Validity::Excluded
    }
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
    if hit.is_beyond_border(point) {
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
