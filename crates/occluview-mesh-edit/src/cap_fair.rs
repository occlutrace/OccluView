//! Cap shape: the surface that carries the scan across a hole.
//!
//! A refined cap is piecewise planar; this module moves its interior onto
//! the thin plate that continues the scan across the rim (Liepa 2003,
//! "Filling Holes in Meshes"), by coordinate descent on the quadratic
//! hinge bending energy of Bergou et al. (2006). The levels run coarse to
//! fine, a sweep never raises the energy, and vertex order is fixed, so the
//! result is deterministic.

use super::cap_refine::RefinedCap;
use crate::numeric::count_as_f32;
use glam::Vec3;

/// Hard bound on sweeps per level (safety valve; tolerance exits earlier).
const MAX_FAIR_SWEEPS: usize = 160;
/// Convergence: stop when the largest vertex move in a sweep is below this
/// fraction of [`cap_scale`].
const FAIR_TOLERANCE_FACTOR: f32 = 1e-5;
/// Cotangents are clamped to ±this. A sliver's cotangent runs to infinity
/// as it flattens, and past this it says nothing about the surface.
const COTANGENT_LIMIT: f32 = 1.0e3;

/// What the scan adds to the hinge at one rim edge: its side of the hinge,
/// fixed while the cap is shaped.
#[derive(Copy, Clone, Debug, Default)]
pub(super) struct RimSupport {
    /// The scan triangle's conormal at the rim edge: in the triangle's plane,
    /// square to the edge, toward the triangle, as long as the edge.
    pub(super) conormal: Vec3,
    /// Area of the scan triangle; zero where the rim edge has none.
    pub(super) area: f32,
}

impl RimSupport {
    /// The support of the scan triangle `(from, to, apex)` across the rim edge
    /// `from..to`.
    pub(super) fn across(from: Vec3, to: Vec3, apex: Vec3) -> Self {
        CotangentFrame::at([from, to, apex]).map_or_else(Self::default, |face| Self {
            conormal: face.cotangents[0] * (apex - to) + face.cotangents[1] * (apex - from),
            area: face.area,
        })
    }
}

/// Cotangents of a triangle's three angles and its area.
struct CotangentFrame {
    cotangents: [f32; 3],
    area: f32,
}

impl CotangentFrame {
    /// `None` for a triangle with no area or no finite corners: a rim can
    /// carry two vertices at one position, and such a triangle has no angles.
    fn at(points: [Vec3; 3]) -> Option<Self> {
        let doubled = (points[1] - points[0])
            .cross(points[2] - points[0])
            .length();
        if !(doubled.is_finite() && doubled > 0.0) {
            return None;
        }
        let cotangents = [0, 1, 2].map(|corner| {
            let (to_next, to_last) = (
                points[(corner + 1) % 3] - points[corner],
                points[(corner + 2) % 3] - points[corner],
            );
            (to_next.dot(to_last) / doubled).clamp(-COTANGENT_LIMIT, COTANGENT_LIMIT)
        });
        Some(Self {
            cotangents,
            area: doubled * 0.5,
        })
    }
}

/// How a cap meets the scan at its rim.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum Continuity {
    /// The cap leaves the rim in the direction the scan arrives: the rim's
    /// hinges count.
    Tangent,
    /// The cap only shares the rim and turns freely on it: no scan hinge. Used
    /// where the tangent surface would run into the scan.
    Position,
}

/// Positions for the generated vertices of `cap`, in their order. `rim` holds
/// the rim positions in ring order and `support[i]` what the scan adds at the
/// rim edge from vertex `i` to the next.
pub(super) fn shape_cap(
    rim: &[Vec3],
    cap: &RefinedCap,
    support: &[RimSupport],
    continuity: Continuity,
) -> Vec<Vec3> {
    let rim_len = rim.len();
    // Work around the rim's centroid, in units of the cap's size: the sums
    // below then do not cancel on a cap far from the origin.
    let mut origin = Vec3::ZERO;
    for &point in rim {
        origin += point;
    }
    origin /= count_as_f32(rim_len.max(1));
    let centred: Vec<Vec3> = rim
        .iter()
        .copied()
        .chain(
            cap.generated
                .iter()
                .map(|vertex| Vec3::from_array(vertex.position)),
        )
        .map(|point| point - origin)
        .collect();
    let scale = cap_scale(&centred);
    let flat: Vec<Vec3> = centred.into_iter().map(|point| point / scale).collect();
    let support: Vec<RimSupport> = match continuity {
        Continuity::Tangent => support
            .iter()
            .map(|support| RimSupport {
                conormal: support.conormal / scale,
                area: support.area / (scale * scale),
            })
            .collect(),
        Continuity::Position => Vec::new(),
    };

    let mut positions = flat.clone();
    let mut placed = rim_len;
    for level in &cap.levels {
        let count = level.vertex_count.min(positions.len());
        if count <= rim_len {
            continue;
        }
        // A new vertex starts midway between its parents, where the level
        // below left them.
        for vertex in placed.max(rim_len)..count {
            if let Some(&[a, b]) = cap.parents.get(vertex - rim_len) {
                positions[vertex] = (positions[a] + positions[b]) * 0.5;
            }
        }
        placed = count;
        LevelHinges::build(&flat[..count], rim_len, &level.triangles, &support)
            .relax(&mut positions[..count]);
    }
    positions
        .into_iter()
        .skip(rim_len)
        .map(|point| point * scale + origin)
        .collect()
}

/// One side of a cap edge: the triangle on it and which of the triangle's
/// corners faces the edge.
#[derive(Copy, Clone)]
struct Side {
    edge: (usize, usize),
    face: usize,
    apex: usize,
}

/// The hinges of one cap level: for every interior edge and every rim edge
/// with scan support, the weighted sum of corner positions that measures how
/// far the two sides are from going straight on. Built once from the flat cap
/// and held fixed while the level is shaped.
struct LevelHinges {
    rim_len: usize,
    /// What a hinge's bend counts for: three over the area of its triangles.
    weights: Vec<f32>,
    /// The scan's side of a rim hinge; zero for a hinge inside the cap.
    fixed: Vec<Vec3>,
    /// Start of each vertex's entries in `corners`; one past the end last.
    offsets: Vec<usize>,
    /// For every vertex, the hinges it is a corner of and its coefficient in
    /// each.
    corners: Vec<(usize, f32)>,
}

impl LevelHinges {
    fn build(
        flat: &[Vec3],
        rim_len: usize,
        triangles: &[[usize; 3]],
        support: &[RimSupport],
    ) -> Self {
        let count = flat.len();
        let faces: Vec<Option<CotangentFrame>> = triangles
            .iter()
            .map(|triangle| {
                triangle
                    .iter()
                    .all(|&vertex| vertex < count)
                    .then(|| CotangentFrame::at(triangle.map(|vertex| flat[vertex])))
                    .flatten()
            })
            .collect();
        // Every side of every triangle, sorted so the two sides of an edge
        // end up together.
        let mut sides: Vec<Side> = Vec::with_capacity(triangles.len() * 3);
        for (face, triangle) in triangles.iter().enumerate() {
            if faces[face].is_none() {
                continue;
            }
            for apex in 0..3 {
                let (u, v) = (triangle[(apex + 1) % 3], triangle[(apex + 2) % 3]);
                sides.push(Side {
                    edge: (u.min(v), u.max(v)),
                    face,
                    apex,
                });
            }
        }
        sides.sort_unstable_by_key(|side| (side.edge, side.face));

        let mut weights: Vec<f32> = Vec::new();
        let mut fixed: Vec<Vec3> = Vec::new();
        // (vertex, hinge, coefficient), gathered per hinge and sorted per
        // vertex below.
        let mut entries: Vec<(usize, usize, f32)> = Vec::new();
        for edge_sides in sides.chunk_by(|left, right| left.edge == right.edge) {
            let mut area = 0.0_f32;
            let mut scan = Vec3::ZERO;
            match *edge_sides {
                [_, _] => {}
                // A rim edge: the scan is the other side, where it gives one.
                [Side { edge: (u, v), .. }] if v < rim_len => {
                    let rim_edge = if v == u + 1 {
                        u
                    } else if u == 0 && v + 1 == rim_len {
                        v
                    } else {
                        continue;
                    };
                    match support.get(rim_edge) {
                        Some(support) if support.area > 0.0 => {
                            area = support.area;
                            scan = support.conormal;
                        }
                        _ => continue,
                    }
                }
                _ => continue,
            }
            let hinge = weights.len();
            for side in edge_sides {
                let Some(face) = faces[side.face].as_ref() else {
                    continue;
                };
                let triangle = triangles[side.face];
                let (u, v) = ((side.apex + 1) % 3, (side.apex + 2) % 3);
                // The triangle's conormal at the edge: each end of the edge
                // pulls the apex by the cotangent at the other end.
                entries.push((triangle[u], hinge, -face.cotangents[v]));
                entries.push((triangle[v], hinge, -face.cotangents[u]));
                entries.push((
                    triangle[side.apex],
                    hinge,
                    face.cotangents[u] + face.cotangents[v],
                ));
                area += face.area;
            }
            weights.push(3.0 / area);
            fixed.push(scan);
        }

        entries.sort_unstable_by_key(|&(vertex, hinge, _)| (vertex, hinge));
        let mut offsets = vec![0_usize; count + 1];
        for &(vertex, _, _) in &entries {
            offsets[vertex + 1] += 1;
        }
        for vertex in 0..count {
            offsets[vertex + 1] += offsets[vertex];
        }
        Self {
            rim_len,
            weights,
            fixed,
            offsets,
            corners: entries
                .into_iter()
                .map(|(_, hinge, coefficient)| (hinge, coefficient))
                .collect(),
        }
    }

    /// Move the interior to the minimum of the bending summed over the
    /// level's hinges.
    fn relax(&self, positions: &mut [Vec3]) {
        let count = positions.len();
        let mut bend = self.fixed.clone();
        for (vertex, &position) in positions.iter().enumerate() {
            for &(hinge, coefficient) in
                &self.corners[self.offsets[vertex]..self.offsets[vertex + 1]]
            {
                bend[hinge] += coefficient * position;
            }
        }
        // How fast the energy grows as an interior vertex moves.
        let curvature: Vec<f32> = (0..count)
            .map(|vertex| {
                self.corners[self.offsets[vertex]..self.offsets[vertex + 1]]
                    .iter()
                    .map(|&(hinge, coefficient)| self.weights[hinge] * coefficient * coefficient)
                    .sum()
            })
            .collect();

        for _ in 0..MAX_FAIR_SWEEPS {
            let mut max_move = 0.0_f32;
            for vertex in self.rim_len..count {
                if !(curvature[vertex].is_finite() && curvature[vertex] > 0.0) {
                    continue;
                }
                let corners = &self.corners[self.offsets[vertex]..self.offsets[vertex + 1]];
                let mut slope = Vec3::ZERO;
                for &(hinge, coefficient) in corners {
                    slope += self.weights[hinge] * coefficient * bend[hinge];
                }
                let step = -slope / curvature[vertex];
                if !step.is_finite() {
                    continue;
                }
                positions[vertex] += step;
                for &(hinge, coefficient) in corners {
                    bend[hinge] += coefficient * step;
                }
                max_move = max_move.max(step.length());
            }
            if max_move <= FAIR_TOLERANCE_FACTOR {
                break;
            }
        }
    }
}

/// A representative geometric scale for the cap: half the bounding-box
/// diagonal. The cap is shaped in units of it, which is also what makes the
/// convergence tolerance a fraction of it.
fn cap_scale(positions: &[Vec3]) -> f32 {
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    for &p in positions {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let diagonal = (hi - lo).length();
    if diagonal.is_finite() && diagonal > 0.0 {
        diagonal * 0.5
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests;
