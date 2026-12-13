//! Incremental Lawson machinery for cap refinement: a cap triangulation with a
//! persistent edge→owner map, a deterministic suspect-edge worklist, and the
//! conforming 2:4 edge bisection.
//!
//! After a split or a flip, the repair worklist tracks edges of rewritten
//! quads that can newly violate the Delaunay criterion.
//! The worklist is a `BTreeSet` and candidate edges are visited in sorted
//! order, so the output stays bit-deterministic run to run.

use std::collections::{BTreeSet, HashMap};

use glam::{Vec2, Vec3};

use super::cap_delaunay::{
    apex_of, circumcircle_verdict, replace_edge_apex, double_signed_area, normalized_quad,
    quad_from_positions, CircleVerdict,
};
use super::cap_support::TakenTriangles;

/// Safety valve on total flips per repair call: 32 per triangle with a floor of
/// 1024. Lawson terminates on planar inputs (inside-flips lexicographically
/// increase the angle vector; tie-flips strictly shorten the diagonal), so the
/// budget only stops degenerate cycling; the 3D path has no such proof.
const FLIP_BUDGET_PER_TRIANGLE: usize = 32;

/// Undirected edge key.
#[inline]
fn edge_key(u: usize, v: usize) -> (usize, usize) {
    (u.min(v), u.max(v))
}

/// A cap triangulation whose edge→owner map stays live across bisections and
/// flips. Triangle slots are stable: a flip rewrites the two owner slots in
/// place, a bisection rewrites both owners and pushes two children.
pub(super) struct CapMesh {
    triangles: Vec<[usize; 3]>,
    owners: HashMap<(usize, usize), Vec<usize>>,
    /// Triangles no flip may produce: the ones the surface already has.
    taken: TakenTriangles,
}

impl CapMesh {
    #[cfg(test)]
    pub(super) fn new(triangles: Vec<[usize; 3]>) -> Self {
        Self::with_taken(triangles, TakenTriangles::new())
    }

    /// A cap triangulation whose flips never produce a `taken` triangle.
    pub(super) fn with_taken(triangles: Vec<[usize; 3]>, taken: TakenTriangles) -> Self {
        let mut owners: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for (slot, &[a, b, c]) in triangles.iter().enumerate() {
            for (u, v) in [(a, b), (b, c), (c, a)] {
                owners.entry(edge_key(u, v)).or_default().push(slot);
            }
        }
        Self {
            triangles,
            owners,
            taken,
        }
    }

    fn is_taken(&self, mut triangle: [usize; 3]) -> bool {
        triangle.sort_unstable();
        self.taken.contains(&triangle)
    }

    pub(super) fn triangles(&self) -> &[[usize; 3]] {
        &self.triangles
    }

    /// Every edge, ascending. A snapshot for one bisection pass; later splits
    /// invalidate entries, so callers re-check with [`Self::owner_pair`].
    pub(super) fn edges_sorted(&self) -> Vec<(usize, usize)> {
        let mut edges: Vec<(usize, usize)> = self.owners.keys().copied().collect();
        edges.sort_unstable();
        edges
    }

    /// The two owner slots of an interior edge, or `None` for rim edges (one
    /// owner), stale keys (zero), and non-manifold noise (three or more).
    pub(super) fn owner_pair(&self, edge: (usize, usize)) -> Option<[usize; 2]> {
        match self.owners.get(&edge).map(Vec::as_slice) {
            Some(&[t1, t2]) => Some([t1, t2]),
            _ => None,
        }
    }

    fn remove_owner(&mut self, edge: (usize, usize), slot: usize) {
        if let Some(list) = self.owners.get_mut(&edge) {
            list.retain(|&owner| owner != slot);
            if list.is_empty() {
                self.owners.remove(&edge);
            }
        }
    }

    fn add_owner(&mut self, edge: (usize, usize), slot: usize) {
        self.owners.entry(edge).or_default().push(slot);
    }

    /// Rewrite the triangle in `slot`, diffing its edges into the owner map.
    fn set_triangle(&mut self, slot: usize, next: [usize; 3]) {
        let previous = self.triangles[slot];
        for (u, v) in [
            (previous[0], previous[1]),
            (previous[1], previous[2]),
            (previous[2], previous[0]),
        ] {
            self.remove_owner(edge_key(u, v), slot);
        }
        for (u, v) in [(next[0], next[1]), (next[1], next[2]), (next[2], next[0])] {
            self.add_owner(edge_key(u, v), slot);
        }
        self.triangles[slot] = next;
    }

    /// Append a new triangle and register its edges.
    fn push_triangle(&mut self, triangle: [usize; 3]) {
        let slot = self.triangles.len();
        self.triangles.push(triangle);
        for (u, v) in [
            (triangle[0], triangle[1]),
            (triangle[1], triangle[2]),
            (triangle[2], triangle[0]),
        ] {
            self.add_owner(edge_key(u, v), slot);
        }
    }

    /// Conforming 2:4 bisection of interior edge `(u, v)` at `midpoint_index`,
    /// which the caller has already pushed. Both owners are split with winding
    /// preserved; the edges around each rewritten quad and the new spokes join
    /// `suspects`.
    pub(super) fn bisect(
        &mut self,
        edge: (usize, usize),
        owners: [usize; 2],
        midpoint_index: usize,
        suspects: &mut BTreeSet<(usize, usize)>,
    ) {
        let (u, v) = edge;
        for slot in owners {
            let parent = self.triangles[slot];
            let mut keeps_u = parent;
            for corner in &mut keeps_u {
                if *corner == v {
                    *corner = midpoint_index;
                }
            }
            let mut keeps_v = parent;
            for corner in &mut keeps_v {
                if *corner == u {
                    *corner = midpoint_index;
                }
            }
            self.set_triangle(slot, keeps_u);
            self.push_triangle(keeps_v);
            // The parent's outer edges and the new spoke all border a rewritten
            // triangle: exactly the edges that can newly violate Delaunay.
            if let Some(apex) = apex_of(parent, u, v) {
                suspects.extend([
                    edge_key(u, apex),
                    edge_key(v, apex),
                    edge_key(midpoint_index, apex),
                ]);
            }
        }
        suspects.extend([edge_key(u, midpoint_index), edge_key(v, midpoint_index)]);
    }

    /// Lawson repair from a seed set: pop suspect edges in ascending order,
    /// flip any interior edge violating the Delaunay criterion (with the
    /// cocircular shorter-diagonal tie-break), and re-seed the four quad
    /// boundary edges of every flip. The flip is judged in the cap's planar
    /// parameterization `uv`.
    pub(super) fn lawson(&mut self, uv: &[Vec2], suspects: BTreeSet<(usize, usize)>) {
        self.lawson_with(suspects, |u, v, apex1, apex2| {
            normalized_quad([uv[u], uv[v], uv[apex1], uv[apex2]])
        });
    }

    /// Projection-free Lawson repair: the same flip criterion, but each quad is
    /// judged in its own tangent frame derived from the four 3D positions. Used
    /// by the projection-free cap path, where no global planar parameterization
    /// exists (the rim's projection self-overlaps).
    pub(super) fn lawson_in_space(&mut self, positions: &[Vec3], suspects: BTreeSet<(usize, usize)>) {
        self.lawson_with(suspects, |u, v, apex1, apex2| {
            quad_from_positions(positions, u, v, apex1, apex2)
        });
    }

    /// Shared flip loop. `quad_of` projects the quad `(u, v, apex1, apex2)` into
    /// 2D, unit-scaled, or returns `None` when it is degenerate.
    fn lawson_with<F>(&mut self, mut suspects: BTreeSet<(usize, usize)>, quad_of: F)
    where
        F: Fn(usize, usize, usize, usize) -> Option<[Vec2; 4]>,
    {
        let mut budget = self
            .triangles
            .len()
            .saturating_mul(FLIP_BUDGET_PER_TRIANGLE)
            .max(1024);
        while let Some(edge) = suspects.pop_first() {
            if budget == 0 {
                break;
            }
            let (u, v) = edge;
            let Some([t1, t2]) = self.owner_pair(edge) else {
                continue;
            };
            let Some((apex1, apex2)) =
                (apex_of(self.triangles[t1], u, v)).zip(apex_of(self.triangles[t2], u, v))
            else {
                continue;
            };
            // The flipped diagonal must be a new edge, or the cap goes
            // non-manifold.
            let diagonal = edge_key(apex1, apex2);
            if self.owners.contains_key(&diagonal) {
                continue;
            }
            // Unit-size quad: the predicates below use absolute tolerances.
            let Some(quad) = quad_of(u, v, apex1, apex2) else {
                continue;
            };
            // `quad` holds (u, v, apex1, apex2); only these four vertices occur
            // in the two owner triangles and in both flip candidates.
            let local = |triangle: [usize; 3]| {
                triangle.map(|vertex| {
                    if vertex == u {
                        0
                    } else if vertex == v {
                        1
                    } else if vertex == apex1 {
                        2
                    } else {
                        3
                    }
                })
            };
            // Convex-quad test: both candidates keep the original winding sign.
            let sign = double_signed_area(&quad, local(self.triangles[t1])).signum();
            let candidate1 = replace_edge_apex(self.triangles[t1], (u, v), apex2);
            let candidate2 = replace_edge_apex(self.triangles[t2], (v, u), apex1);
            let area1 = double_signed_area(&quad, local(candidate1));
            let area2 = double_signed_area(&quad, local(candidate2));
            if area1 * sign <= f32::EPSILON || area2 * sign <= f32::EPSILON {
                continue;
            }
            if self.is_taken(candidate1) || self.is_taken(candidate2) {
                continue;
            }
            let verdict = circumcircle_verdict(quad[0], quad[1], quad[2], quad[3]);
            let flip = match verdict {
                CircleVerdict::Inside => true,
                CircleVerdict::Tie => {
                    let old_len = quad[0].distance_squared(quad[1]);
                    let new_len = quad[2].distance_squared(quad[3]);
                    new_len < old_len * 0.999
                }
                CircleVerdict::Outside => false,
            };
            if flip {
                self.set_triangle(t1, candidate1);
                self.set_triangle(t2, candidate2);
                budget -= 1;
                suspects.extend([
                    edge_key(u, apex1),
                    edge_key(u, apex2),
                    edge_key(v, apex1),
                    edge_key(v, apex2),
                ]);
            }
        }
    }
}

#[cfg(test)]
mod tests;
