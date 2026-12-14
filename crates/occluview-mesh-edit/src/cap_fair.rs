//! Cap shaping: generated cap vertex positions for a refined rim-only cap, from the
//! rim and, in tangent mode, the scan hinge across each rim edge. Does not refine the
//! cap or touch the scan.

use glam::Vec3;

use super::cap_refine::RefinedCap;
use crate::numeric::count_as_f32;

/// Most relaxation sweeps per level.
const MAX_FAIR_SWEEPS: usize = 160;

/// Stop when no vertex moves more than this fraction of the cap scale.
const FAIR_TOLERANCE_FACTOR: f32 = 1e-5;

/// Clamp on a triangle's cotangents; near-degenerate triangles would otherwise
/// dominate the hinge weights.
const COTANGENT_LIMIT: f32 = 1.0e3;

/// Scan-side hinge data for one rim edge: the cotangent conormal of the scan
/// triangle across the edge and that triangle's area.
#[derive(Copy, Clone, Debug, Default)]
pub(super) struct RimSupport {
    /// Cotangent-weighted conormal across the rim edge; not normalized.
    pub(super) conormal: Vec3,
    /// Area of the scan triangle in mm²; zero when there is no valid triangle.
    area: f32,
}

impl RimSupport {
    /// Build from the scan triangle `[from, to, apex]` across the rim edge
    /// `from..to`; zero for a degenerate or non-finite triangle.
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

/// Fairing mode at the rim: `Tangent` adds the scan's across-rim conormal to
/// the bending energy; `Position` uses the rim positions alone.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum Continuity {
    Tangent,
    Position,
}

/// Positions of the generated vertices of `cap`, in `cap.generated` order; the rim
/// vertices keep their positions. `rim` is in ring order and `support[i]` spans the
/// edge to vertex `i + 1`; a missing or degenerate entry adds no scan hinge across
/// that edge. `Continuity::Tangent` folds against those hinges, `Continuity::Position`
/// ignores them and leaves the rim edges free.
pub(super) fn shape_cap(
    rim: &[Vec3],
    cap: &RefinedCap,
    support: &[RimSupport],
    continuity: Continuity,
) -> Vec<Vec3> {
    let rim_len = rim.len();
    // Work around the rim centroid so the sums do not cancel far from the origin.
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

struct LevelHinges {
    rim_len: usize,
    weights: Vec<f32>,
    fixed: Vec<Vec3>,
    offsets: Vec<usize>,
    /// Per-vertex `(hinge, coefficient)` pairs in compressed row order.
    hinge_terms: Vec<(usize, f32)>,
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
            hinge_terms: entries
                .into_iter()
                .map(|(_, hinge, coefficient)| (hinge, coefficient))
                .collect(),
        }
    }

    /// Relax the interior toward the minimum of the summed bending energy, stopping
    /// when no vertex moves more than `FAIR_TOLERANCE_FACTOR` or the sweep cap is hit.
    fn relax(&self, positions: &mut [Vec3]) {
        let count = positions.len();
        let mut bend = self.fixed.clone();
        for (vertex, &position) in positions.iter().enumerate() {
            for &(hinge, coefficient) in
                &self.hinge_terms[self.offsets[vertex]..self.offsets[vertex + 1]]
            {
                bend[hinge] += coefficient * position;
            }
        }
        let curvature: Vec<f32> = (0..count)
            .map(|vertex| {
                self.hinge_terms[self.offsets[vertex]..self.offsets[vertex + 1]]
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
                let terms = &self.hinge_terms[self.offsets[vertex]..self.offsets[vertex + 1]];
                let mut slope = Vec3::ZERO;
                for &(hinge, coefficient) in terms {
                    slope += self.weights[hinge] * coefficient * bend[hinge];
                }
                let step = -slope / curvature[vertex];
                if !step.is_finite() {
                    continue;
                }
                positions[vertex] += step;
                for &(hinge, coefficient) in terms {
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

/// Half the bounding-box diagonal; the cap is shaped in units of it. Returns 1.0 when
/// the box has no extent.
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
