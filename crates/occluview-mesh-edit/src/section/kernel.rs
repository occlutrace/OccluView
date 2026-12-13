use super::plane::SectionPlane;
use super::stitch::{cmp_point, stitch};
use glam::DVec3;

/// Squared length threshold; segments below it (length < 1.0e-9 units) are dropped.
const SEGMENT_MIN_SQ: f64 = 1.0e-9 * 1.0e-9;

/// One stitched contour polyline of a plane–mesh intersection.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionPolyline {
    /// Ordered contour points in the input coordinate space (`f64`).
    pub points: Vec<DVec3>,
    /// Whether the polyline forms a closed loop (last point joins the first).
    pub closed: bool,
}

/// The result of a plane–mesh section: zero or more contour polylines.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SectionResult {
    /// Contour polylines, deterministically ordered by their first point.
    pub polylines: Vec<SectionPolyline>,
}

/// Intersect a triangle mesh with `plane` and return the contour polylines.
///
/// `positions` are the vertex positions and `indices` are triangle indices in
/// chunks of three. Out-of-range indices or nonfinite positions skip their
/// triangle. The output is deterministic and independent of triangle order.
#[must_use]
pub fn plane_section(
    positions: &[[f32; 3]],
    indices: &[u32],
    plane: SectionPlane,
) -> SectionResult {
    plane_section_f64(
        positions,
        indices,
        plane.normal_f64(),
        f64::from(plane.distance),
    )
}

/// Intersect with `normal · p = offset` in `f64`; `normal` must be unit length.
pub(crate) fn plane_section_f64(
    positions: &[[f32; 3]],
    indices: &[u32],
    normal: DVec3,
    offset: f64,
) -> SectionResult {
    let mut segments = Vec::new();
    for tri in indices.as_chunks::<3>().0 {
        if let Some(segment) = triangle_segment(positions, [tri[0], tri[1], tri[2]], normal, offset)
        {
            segments.push(segment);
        }
    }
    stitch(segments)
}

/// One intersection segment produced by a single crossing triangle.
pub(super) struct Segment {
    pub(super) a: DVec3,
    pub(super) b: DVec3,
}

/// Compute the intersection segment for one triangle against the plane whose
/// normal is `normal` and offset is `offset`.
///
/// Returns `None` when the triangle does not straddle the plane, has an
/// out-of-range index, a nonfinite position, or a degenerate segment.
/// Half-open: `proj >= offset` is the kept side.
pub(super) fn triangle_segment(
    positions: &[[f32; 3]],
    tri: [u32; 3],
    normal: DVec3,
    offset: f64,
) -> Option<Segment> {
    let p = [
        promote(positions, tri[0])?,
        promote(positions, tri[1])?,
        promote(positions, tri[2])?,
    ];
    let proj = [normal.dot(p[0]), normal.dot(p[1]), normal.dot(p[2])];
    let positive = [proj[0] >= offset, proj[1] >= offset, proj[2] >= offset];
    let kept = positive.iter().filter(|side| **side).count();
    if kept == 0 || kept == 3 {
        return None;
    }
    // The apex is the minority vertex; the two crossing edges share it.
    let apex = minority_index(positive, kept);
    let other = [(apex + 1) % 3, (apex + 2) % 3];
    let first = edge_point(p[apex], p[other[0]], proj[apex], proj[other[0]], offset);
    let second = edge_point(p[apex], p[other[1]], proj[apex], proj[other[1]], offset);
    if (first - second).length_squared() < SEGMENT_MIN_SQ {
        return None;
    }
    Some(Segment {
        a: first,
        b: second,
    })
}

/// Promote a finite vertex position to `f64`, or reject invalid data.
pub(super) fn promote(positions: &[[f32; 3]], index: u32) -> Option<DVec3> {
    let index = usize::try_from(index).ok()?;
    let v = positions.get(index)?;
    let point = DVec3::new(f64::from(v[0]), f64::from(v[1]), f64::from(v[2]));
    point.is_finite().then_some(point)
}

/// Index of the minority vertex given the per-vertex kept-side booleans.
fn minority_index(positive: [bool; 3], kept: usize) -> usize {
    // Exactly one vertex matches the minority side.
    let target = kept == 1;
    positive
        .iter()
        .position(|side| *side == target)
        .unwrap_or(0)
}

/// Intersection point where the plane crosses the edge `from -> to`.
///
/// `proj_from`/`proj_to` are the endpoints' projections onto the plane normal.
/// On-plane endpoints return the exact stored vertex so coincident contour
/// points stay bit-identical across adjacent triangles.
#[allow(clippy::float_cmp)] // exact equality intentionally detects on-plane vertices
fn edge_point(from: DVec3, to: DVec3, proj_from: f64, proj_to: f64, offset: f64) -> DVec3 {
    if proj_from == offset {
        return from;
    }
    if proj_to == offset {
        return to;
    }
    // Adjacent faces may traverse the same edge in opposite directions.
    // Evaluate it in one coordinate order so their endpoints are bit-identical
    // even when the absolute roundoff is larger than the stitching grid.
    let (from, to, proj_from, proj_to) = if cmp_point(from, to).is_gt() {
        (to, from, proj_to, proj_from)
    } else {
        (from, to, proj_from, proj_to)
    };
    let denom = proj_from - proj_to;
    if denom == 0.0 {
        // Parallel edge guard; the caller drops the zero-length segment.
        return from;
    }
    let t = (proj_from - offset) / denom;
    from + (to - from) * t
}
