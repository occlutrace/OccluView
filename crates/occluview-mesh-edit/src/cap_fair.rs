//! Cap shape across a hole. Does not refine the cap or move the scan.

use glam::{DVec3, Vec3};

use super::cap_refine::RefinedCap;
use crate::numeric::{count_as_f32, narrow_f64_to_f32};

const MAX_FAIR_SWEEPS: usize = 160;

const FAIR_TOLERANCE_FACTOR: f32 = 1e-5;

const COTANGENT_LIMIT: f32 = 1.0e3;

/// Scan-side rim support across one rim edge; zero when the scan triangle is missing or degenerate.
#[derive(Copy, Clone, Debug, Default)]
pub(super) struct RimSupport {
    pub(super) conormal: Vec3,
    area: f32,
}

impl RimSupport {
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

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum Continuity {
    Tangent,
    Position,
}

/// Generated positions in `cap.generated` order; `support[i]` spans rim edge `i -> i + 1` (`Position` ignores it).
pub(super) fn shape_cap(
    rim: &[Vec3],
    cap: &RefinedCap,
    support: &[RimSupport],
    continuity: Continuity,
) -> Vec<Vec3> {
    let rim_len = rim.len();
    // Work around the rim centroid so the sums do not cancel far from the origin.
    let mut origin = DVec3::ZERO;
    for &point in rim {
        origin += point.as_dvec3();
    }
    origin /= f64::from(count_as_f32(rim_len.max(1)));
    let centred: Vec<Vec3> = rim
        .iter()
        .copied()
        .chain(
            cap.generated
                .iter()
                .map(|vertex| Vec3::from_array(vertex.position)),
        )
        .map(|point| (point.as_dvec3() - origin).as_vec3())
        .collect();
    if centred.iter().any(|point| !point.is_finite()) {
        return vec![Vec3::NAN; cap.generated.len()];
    }
    let origin = origin.as_vec3();
    let scale = cap_scale(&centred);
    let flat: Vec<Vec3> = centred.into_iter().map(|point| point / scale).collect();
    if flat.iter().any(|point| !point.is_finite()) {
        return vec![Vec3::NAN; cap.generated.len()];
    }
    let scale_squared = f64::from(scale) * f64::from(scale);
    let support: Vec<RimSupport> = match continuity {
        Continuity::Tangent => support
            .iter()
            .map(|support| {
                let area = f64::from(support.area) / scale_squared;
                RimSupport {
                    conormal: support.conormal / scale,
                    area: if area.is_finite() && area > 0.0 {
                        narrow_f64_to_f32(area.min(f64::from(f32::MAX)))
                    } else {
                        0.0
                    },
                }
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
                positions[vertex] = Vec3::new(
                    average_f32(positions[a].x, positions[b].x),
                    average_f32(positions[a].y, positions[b].y),
                    average_f32(positions[a].z, positions[b].z),
                );
            }
        }
        placed = count;
        LevelHinges::build(&flat[..count], rim_len, &level.triangles, &support)
            .relax(&mut positions[..count]);
    }
    let out: Vec<Vec3> = positions
        .into_iter()
        .skip(rim_len)
        .map(|point| point * scale + origin)
        .collect();
    if out.iter().any(|point| !point.is_finite()) {
        vec![Vec3::NAN; cap.generated.len()]
    } else {
        out
    }
}

#[expect(
    clippy::manual_midpoint,
    reason = "preserve established last-bit cap geometry while avoiding overflow"
)]
fn average_f32(a: f32, b: f32) -> f32 {
    let midpoint = (a + b) * 0.5;
    if midpoint.is_finite() || !a.is_finite() || !b.is_finite() {
        midpoint
    } else {
        a * 0.5 + b * 0.5
    }
}

#[derive(Copy, Clone)]
struct Side {
    edge: (usize, usize),
    face: usize,
    corner: usize,
}

fn hinge_support(
    edge_sides: &[Side],
    rim_len: usize,
    support: &[RimSupport],
) -> Option<(f32, Vec3)> {
    match *edge_sides {
        [_, _] => Some((0.0, Vec3::ZERO)),
        [Side { edge: (u, v), .. }] if v < rim_len => {
            let rim_edge = if v == u + 1 {
                u
            } else if u == 0 && v + 1 == rim_len {
                v
            } else {
                return None;
            };
            let support = support.get(rim_edge)?;
            (support.area > 0.0).then_some((support.area, support.conormal))
        }
        _ => None,
    }
}

struct LevelHinges {
    rim_len: usize,
    weights: Vec<f32>,
    fixed: Vec<Vec3>,
    offsets: Vec<usize>,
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
            for corner in 0..3 {
                let (u, v) = (triangle[(corner + 1) % 3], triangle[(corner + 2) % 3]);
                sides.push(Side {
                    edge: (u.min(v), u.max(v)),
                    face,
                    corner,
                });
            }
        }
        sides.sort_unstable_by_key(|side| (side.edge, side.face));

        let mut weights: Vec<f32> = Vec::new();
        let mut fixed: Vec<Vec3> = Vec::new();
        let mut entries: Vec<(usize, usize, f32)> = Vec::new();
        for edge_sides in sides.chunk_by(|left, right| left.edge == right.edge) {
            let Some((mut area, scan)) = hinge_support(edge_sides, rim_len, support) else {
                continue;
            };
            let hinge = weights.len();
            for side in edge_sides {
                let Some(face) = faces[side.face].as_ref() else {
                    continue;
                };
                let triangle = triangles[side.face];
                let (u, v) = ((side.corner + 1) % 3, (side.corner + 2) % 3);
                entries.push((triangle[u], hinge, -face.cotangents[v]));
                entries.push((triangle[v], hinge, -face.cotangents[u]));
                entries.push((
                    triangle[side.corner],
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

fn cap_scale(positions: &[Vec3]) -> f32 {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for &p in positions {
        let p = p.as_dvec3();
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let diagonal = (hi - lo).length();
    if diagonal.is_finite() && diagonal > 0.0 {
        let half = diagonal * 0.5;
        let half = narrow_f64_to_f32(half.min(f64::from(f32::MAX)));
        if half.is_finite() && half > 0.0 {
            half
        } else {
            1.0
        }
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests;
