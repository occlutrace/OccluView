use super::plane::SectionPlane;
use super::stitch::{cmp_point, stitch};
use glam::DVec3;

/// Segments shorter than 1e-9 units are dropped.
const SEGMENT_MIN_SQ: f64 = 1.0e-9 * 1.0e-9;

#[derive(Clone, Debug, PartialEq)]
pub struct SectionPolyline {
    /// Contour points in input coordinate space.
    pub points: Vec<DVec3>,
    /// Closed loop: last point joins the first.
    pub closed: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SectionResult {
    /// Contours, ordered by their first point.
    pub polylines: Vec<SectionPolyline>,
}

/// Intersect a triangle mesh with `plane`.
///
/// Out-of-range indices and non-finite positions skip their triangle; the output
/// is deterministic.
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

/// Intersection segment for one triangle, or `None` when it does not straddle
/// the plane or its data is invalid.
///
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
    let target = kept == 1;
    positive
        .iter()
        .position(|side| *side == target)
        .unwrap_or(0)
}

/// Intersection point where the plane crosses the edge `from -> to`.
///
/// On-plane endpoints return the exact stored vertex, so adjacent triangles
/// agree bit for bit.
#[allow(clippy::float_cmp)] // exact equality intentionally detects on-plane vertices
fn edge_point(from: DVec3, to: DVec3, proj_from: f64, proj_to: f64, offset: f64) -> DVec3 {
    if proj_from == offset {
        return from;
    }
    if proj_to == offset {
        return to;
    }
    // Evaluate in one coordinate order so adjacent faces agree bit for bit.
    let (from, to, proj_from, proj_to) = if cmp_point(from, to).is_gt() {
        (to, from, proj_to, proj_from)
    } else {
        (from, to, proj_from, proj_to)
    };
    let denom = proj_from - proj_to;
    if denom == 0.0 {
        // Parallel edge; the caller drops the zero-length segment.
        return from;
    }
    let t = (proj_from - offset) / denom;
    from + (to - from) * t
}
