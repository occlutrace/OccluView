//! Cap shape: the surface that carries the scan across a hole.
//!
//! Shapes a refined cap's interior onto the thin plate continuing the scan
//! across the rim. Does not refine the cap or touch the scan.

use super::cap_refine::RefinedCap;
use crate::numeric::count_as_f32;
use glam::Vec3;

/// Hard bound on sweeps per level; the tolerance usually exits earlier.
const MAX_FAIR_SWEEPS: usize = 160;
/// Stop when the largest vertex move in a sweep falls below this fraction of [`cap_scale`].
const FAIR_TOLERANCE_FACTOR: f32 = 1e-5;
/// Cotangent clamp; past it a sliver's cotangent says nothing about the surface.
const COTANGENT_LIMIT: f32 = 1.0e3;

/// What the scan adds to a hinge at one rim edge, fixed while the cap is shaped.
#[derive(Copy, Clone, Debug, Default)]
pub(super) struct RimSupport {
    /// In the scan plane, square to the edge, edge-length long.
    pub(super) conormal: Vec3,
    pub(super) area: f32,
}

impl RimSupport {
    /// Support of the scan triangle `(from, to, apex)` across the rim edge `from..to`.
    pub(super) fn across(from: Vec3, to: Vec3, apex: Vec3) -> Self {
        CotangentFrame::at([from, to, apex]).map_or_else(Self::default, |face| Self {
            conormal: face.cotangents[0] * (apex - to) + face.cotangents[1] * (apex - from),
            area: face.area,
        })
    }
}

struct CotangentFrame {
    cotangents: [f32; 3],
    area: f32,
}

impl CotangentFrame {
    /// `None` for a triangle with no area or a non-finite corner.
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
    /// The cap leaves the rim in the scan's direction, so the rim hinges count.
    Tangent,
    /// The cap only shares the rim and turns freely on it; no scan hinge.
    Position,
}

/// Positions of the generated vertices of `cap`. `rim` is in ring order;
/// `support[i]` spans the edge to vertex `i + 1`.
pub(super) fn shape_cap(
    rim: &[Vec3],
    cap: &RefinedCap,
    support: &[RimSupport],
    continuity: Continuity,
) -> Vec<Vec3> {
    let rim_len = rim.len();
    // Work around the rim's centroid so the sums do not cancel far from the origin.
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

#[derive(Copy, Clone)]
struct Side {
    edge: (usize, usize),
    face: usize,
    apex: usize,
}

/// Hinge terms for one cap level, built from the flat cap and held fixed while shaping.
struct LevelHinges {
    rim_len: usize,
    weights: Vec<f32>,
    fixed: Vec<Vec3>,
    /// Start of each vertex's entries in `corners`; one past the end last.
    offsets: Vec<usize>,
    /// For each vertex, the hinges it is a corner of and its coefficient.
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
        // Every side of every triangle, sorted so both sides of an edge are together.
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
        let mut entries: Vec<(usize, usize, f32)> = Vec::new();
        for edge_sides in sides.chunk_by(|left, right| left.edge == right.edge) {
            let mut area = 0.0_f32;
            let mut scan = Vec3::ZERO;
            match *edge_sides {
                [_, _] => {}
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

    /// Move the interior to the minimum of the summed bending energy.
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

/// Half the bounding-box diagonal; the cap is shaped in units of it.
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
