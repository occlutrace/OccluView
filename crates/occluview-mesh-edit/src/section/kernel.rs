use glam::DVec3;

use super::plane::SectionPlane;
use super::stitch::{cmp_point, stitch};

/// Squared length below which a crossing is degenerate and dropped, in input units squared.
const SEGMENT_MIN_SQ: f64 = 1.0e-9 * 1.0e-9;

/// One connected contour where the plane crosses the mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionPolyline {
    /// Contour vertices in walk order; the repeated closing point is omitted.
    pub points: Vec<DVec3>,
    /// Whether the last point links back to the first.
    pub closed: bool,
}

/// Contours from one plane cut through a mesh.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SectionResult {
    /// Contours, ordered by their first point.
    pub polylines: Vec<SectionPolyline>,
}

/// Intersect a triangle mesh with `plane`.
///
/// `positions` are `f32` triples and `indices` holds three vertex indices per
/// triangle; a trailing partial triangle is ignored. A triangle with an
/// out-of-range index or a non-finite vertex is skipped. A vertex exactly on
/// the plane counts as on the positive side.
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

/// Intersect with `normal · p = offset` in `f64`; `normal` is used as given and is
/// unit length within the tolerance enforced by [`SectionPlane::new`]. Triangles
/// with an out-of-range index or a non-finite position are skipped.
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

/// The two unordered endpoints of one triangle-plane crossing.
pub(super) struct Segment {
    pub(super) a: DVec3,
    pub(super) b: DVec3,
}

/// Crossing segment of a triangle that straddles the plane; `None` when all
/// three vertices are on the same side, with on-plane counted positive.
fn triangle_segment(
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

fn promote(positions: &[[f32; 3]], index: u32) -> Option<DVec3> {
    let index = usize::try_from(index).ok()?;
    let v = positions.get(index)?;
    let point = DVec3::new(f64::from(v[0]), f64::from(v[1]), f64::from(v[2]));
    point.is_finite().then_some(point)
}

fn minority_index(positive: [bool; 3], kept: usize) -> usize {
    let target = kept == 1;
    positive
        .iter()
        .position(|side| *side == target)
        .unwrap_or(0)
}

/// Plane crossing on edge `from -> to`; an on-plane endpoint returns the stored
/// vertex. Endpoints are ordered by [`cmp_point`] before interpolation, so either
/// endpoint order yields the same point.
#[expect(clippy::float_cmp)] // exact equality intentionally detects on-plane vertices
fn edge_point(from: DVec3, to: DVec3, proj_from: f64, proj_to: f64, offset: f64) -> DVec3 {
    if proj_from == offset {
        return from;
    }
    if proj_to == offset {
        return to;
    }
    let (from, to, proj_from, proj_to) = if cmp_point(from, to).is_gt() {
        (to, from, proj_to, proj_from)
    } else {
        (from, to, proj_from, proj_to)
    };
    let denom = proj_from - proj_to;
    if denom == 0.0 {
        return from;
    }
    let t = (proj_from - offset) / denom;
    from + (to - from) * t
}
