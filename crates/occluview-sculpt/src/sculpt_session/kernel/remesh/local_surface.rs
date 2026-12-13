//! The surface a live remesh edit must stay on, read from the edit's own
//! neighbourhood: the faces around one or two vertices, sampled before the
//! edit. The checks read at most two vertex stars.

use super::*;
use occluview_geometry::closest_point_on_triangle;

/// Faces around one or two vertices at their positions before an edit. Fixed
/// capacity; a patch that would exceed it is refused, not grown.
pub(in crate::sculpt_session::kernel) struct LocalSurface {
    faces: [(u32, [DVec3; 3]); Self::CAPACITY],
    len: usize,
}

impl LocalSurface {
    const CAPACITY: usize = 32;

    pub(in crate::sculpt_session::kernel) fn new() -> Self {
        Self {
            faces: [(u32::MAX, [DVec3::ZERO; 3]); Self::CAPACITY],
            len: 0,
        }
    }

    pub(in crate::sculpt_session::kernel) fn clear(&mut self) {
        self.len = 0;
    }

    /// Add one face. False when the patch is full.
    pub(in crate::sculpt_session::kernel) fn push(
        &mut self,
        face: u32,
        corners: [DVec3; 3],
    ) -> bool {
        if self.len == Self::CAPACITY {
            return false;
        }
        self.faces[self.len] = (face, corners);
        self.len += 1;
        true
    }

    fn filled(&self) -> &[(u32, [DVec3; 3])] {
        &self.faces[..self.len]
    }

    /// Closest point of the patch to `point`, with its distance.
    pub(in crate::sculpt_session::kernel) fn nearest(&self, point: DVec3) -> Option<(DVec3, f64)> {
        let mut best: Option<(DVec3, f64)> = None;
        for &(_, [a, b, c]) in self.filled() {
            let candidate = closest_point_on_triangle(point, a, b, c);
            let distance = (candidate - point).length();
            if distance.is_finite() && best.is_none_or(|(_, nearest)| distance < nearest) {
                best = Some((candidate, distance));
            }
        }
        best
    }

    /// Whether `point` lies within `tolerance` of the patch. The face named by
    /// `hint` is tried first, since a sample on an edited face usually lies on
    /// its old position.
    pub(in crate::sculpt_session::kernel) fn within(
        &self,
        point: DVec3,
        tolerance: f64,
        hint: Option<u32>,
    ) -> bool {
        let close = |corners: [DVec3; 3]| {
            (closest_point_on_triangle(point, corners[0], corners[1], corners[2]) - point).length()
                <= tolerance
        };
        if let Some(hint) = hint {
            if let Some(&(_, corners)) = self.filled().iter().find(|(face, _)| *face == hint) {
                if close(corners) {
                    return true;
                }
            }
        }
        self.filled()
            .iter()
            .any(|&(face, corners)| Some(face) != hint && close(corners))
    }

    /// Whether a new face stays on the patch: its edge midpoints and its
    /// centroid all lie within `tolerance`. These are the points where a
    /// retriangulation of points on a surface departs from that surface.
    pub(in crate::sculpt_session::kernel) fn covers(
        &self,
        triangle: [DVec3; 3],
        tolerance: f64,
        hint: Option<u32>,
    ) -> bool {
        let [a, b, c] = triangle;
        [
            ((a + b) * 0.5),
            ((b + c) * 0.5),
            ((c + a) * 0.5),
            (((a + b) + c) * (1.0 / 3.0)),
        ]
        .into_iter()
        .all(|sample| self.within(sample, tolerance, hint))
    }
}

impl SculptSession {
    /// The live faces around `groups`, each once, at their current positions.
    /// `None` when a face is missing from the topology or the patch is full.
    pub(in crate::sculpt_session::kernel) fn local_surface(
        &self,
        groups: &[u32],
    ) -> Option<LocalSurface> {
        let mut patch = LocalSurface::new();
        self.fill_local_surface(groups, &mut patch).then_some(patch)
    }

    /// Refill `patch` with every live face around `groups`, each once, at
    /// current positions. False when a face is missing from the topology or the
    /// patch is full.
    pub(in crate::sculpt_session::kernel) fn fill_local_surface(
        &self,
        groups: &[u32],
        patch: &mut LocalSurface,
    ) -> bool {
        patch.clear();
        for &group in groups {
            for &face in self.topology.incident_triangles(group) {
                if patch.filled().iter().any(|(seen, _)| *seen == face) {
                    continue;
                }
                let Some(corners) = self.topology.triangle(face) else {
                    return false;
                };
                if !patch.push(face, corners.map(|corner| self.group_v(corner))) {
                    return false;
                }
            }
        }
        true
    }
}
