//! Plane section kernel turning mesh triangles into stitched contours.

use glam::DVec3;

use super::plane::SectionPlane;
use super::stitch::{cmp_point, stitch};

/// Segments shorter than this fraction of the triangle's longest edge are point touches.
const SEGMENT_MIN_RELATIVE_SQ: f64 = 1.0e-9 * 1.0e-9;

/// A side of a contour's walk direction, seen with the plane normal toward the viewer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContourSide {
    /// Counter-clockwise of the walk direction.
    Left,
    /// Clockwise of the walk direction.
    Right,
}

impl ContourSide {
    pub(crate) const fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

/// One contour where the plane crosses the mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionPolyline {
    /// Contour vertices in walk order, without the repeated closing point.
    pub points: Vec<DVec3>,
    /// Whether the last point links back to the first.
    pub closed: bool,
    /// Side behind the outward-wound triangles, taken from most of the contour's segments;
    /// `None` when their windings are evenly split.
    pub material: Option<ContourSide>,
}

/// All contours from one plane cut.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SectionResult {
    /// Contours ordered by first point.
    pub polylines: Vec<SectionPolyline>,
}

/// Intersect a triangle mesh with `plane`, skipping invalid vertices.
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

/// Section of one triangle, directed with the triangle's back on the left.
pub(super) struct Segment {
    pub(super) a: DVec3,
    pub(super) b: DVec3,
}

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
    let edge_scale_sq = (p[1] - p[0])
        .length_squared()
        .max((p[2] - p[1]).length_squared())
        .max((p[0] - p[2]).length_squared());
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
    if (first - second).length_squared() < edge_scale_sq * SEGMENT_MIN_RELATIVE_SQ {
        return None;
    }
    // With the apex above the plane, `first` to `second` has the back of the face on its left.
    let (a, b) = if positive[apex] {
        (first, second)
    } else {
        (second, first)
    };
    Some(Segment { a, b })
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

#[expect(
    clippy::float_cmp,
    reason = "exact equality intentionally detects on-plane vertices"
)]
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
