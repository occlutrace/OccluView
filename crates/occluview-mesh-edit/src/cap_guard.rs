//! Post-cap self-intersection guard: whether a candidate cap pierces itself or
//! the surface near its rim, or reuses a surface triangle. Pairs sharing a vertex
//! id are skipped; only strictly interior contact in `f64` counts.

use std::collections::HashSet;

use glam::{DVec3, Vec3};

use super::cap_support::TakenTriangles;
use super::MeshEditBuffers;

/// Parameter margin that keeps edge or endpoint contact out of the interior test (dimensionless).
const PIERCE_EPSILON: f64 = 1e-9;

/// Vertex-to-triangle incidence in compressed row form: `offsets[v]..offsets[v + 1]`
/// indexes `data`, which holds the triangle slots that use vertex `v`.
pub(super) struct VertexTriangleIncidence {
    offsets: Vec<usize>,
    data: Vec<usize>,
}

impl VertexTriangleIncidence {
    /// Build from `mesh.indices`; out-of-range vertex indices are ignored.
    pub(super) fn build(mesh: &MeshEditBuffers) -> Self {
        let vertex_count = mesh.vertices.len();
        let mut counts = vec![0_usize; vertex_count + 1];
        for &index in &mesh.indices {
            let vertex = index as usize;
            if vertex < vertex_count {
                counts[vertex + 1] += 1;
            }
        }
        for slot in 1..counts.len() {
            counts[slot] += counts[slot - 1];
        }
        let mut data = vec![0_usize; *counts.last().unwrap_or(&0)];
        let mut cursor = counts.clone();
        for (triangle, tri) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
            for &index in tri {
                let vertex = index as usize;
                if vertex < vertex_count {
                    data[cursor[vertex]] = triangle;
                    cursor[vertex] += 1;
                }
            }
        }
        Self {
            offsets: counts,
            data,
        }
    }

    /// Triangle slots that use `vertex`, ascending; empty when `vertex` is out of range.
    pub(super) fn triangles_of(&self, vertex: usize) -> &[usize] {
        if vertex + 1 >= self.offsets.len() {
            return &[];
        }
        &self.data[self.offsets[vertex]..self.offsets[vertex + 1]]
    }
}

/// One candidate cap in local indices: `0..rim.len()` are rim positions, the rest
/// generated vertices at `generated_base + (local - rim.len())`.
pub(super) struct CapCandidate<'a> {
    pub(super) rim: &'a [usize],
    pub(super) rim_positions: &'a [Vec3],
    /// Empty for plain caps.
    pub(super) generated: &'a [Vec3],
    pub(super) generated_base: usize,
    pub(super) triangles: &'a [[usize; 3]],
}

/// Whether the cap pierces itself or the surface around `ring_set`.
pub(super) fn candidate_pierces(
    mesh: &MeshEditBuffers,
    incidence: &VertexTriangleIncidence,
    ring_set: &HashSet<usize>,
    candidate: &CapCandidate<'_>,
) -> bool {
    let (cap, surround) = guard_triangles(mesh, incidence, ring_set, candidate);
    cap_pierces(&cap, &surround)
}

/// Piercing cap triangle indices, ascending; empty when [`candidate_pierces`] is false.
pub(super) fn piercing_cap_triangles(
    mesh: &MeshEditBuffers,
    incidence: &VertexTriangleIncidence,
    ring_set: &HashSet<usize>,
    candidate: &CapCandidate<'_>,
) -> Vec<usize> {
    let (cap, surround) = guard_triangles(mesh, incidence, ring_set, candidate);
    let mut piercing: Vec<usize> = Vec::new();
    piercing_pairs(&cap, &surround, |first, second| {
        piercing.extend(
            [first, second]
                .into_iter()
                .filter(|&index| index < cap.len()),
        );
        false
    });
    piercing.sort_unstable();
    piercing.dedup();
    piercing
}

fn guard_triangles(
    mesh: &MeshEditBuffers,
    incidence: &VertexTriangleIncidence,
    ring_set: &HashSet<usize>,
    candidate: &CapCandidate<'_>,
) -> (Vec<GuardTriangle>, Vec<GuardTriangle>) {
    let local = |index: usize| -> (usize, Vec3) {
        if index < candidate.rim.len() {
            (candidate.rim[index], candidate.rim_positions[index])
        } else {
            let interior = index - candidate.rim.len();
            (
                candidate.generated_base + interior,
                candidate
                    .generated
                    .get(interior)
                    .copied()
                    .unwrap_or(Vec3::ZERO),
            )
        }
    };
    let cap: Vec<GuardTriangle> = candidate
        .triangles
        .iter()
        .map(|&[a, b, c]| {
            let corners = [local(a), local(b), local(c)];
            GuardTriangle {
                ids: corners.map(|(id, _)| id),
                positions: corners.map(|(_, position)| position),
            }
        })
        .collect();

    // Sorted and deduped so HashSet iteration order does not matter.
    let mut nearby: Vec<usize> = ring_set
        .iter()
        .flat_map(|&vertex| incidence.triangles_of(vertex).iter().copied())
        .collect();
    nearby.sort_unstable();
    nearby.dedup();
    let surround: Vec<GuardTriangle> = nearby
        .into_iter()
        .map(|triangle| {
            let base = triangle * 3;
            let ids = [
                mesh.indices[base] as usize,
                mesh.indices[base + 1] as usize,
                mesh.indices[base + 2] as usize,
            ];
            GuardTriangle {
                ids,
                positions: ids.map(|id| {
                    mesh.vertices
                        .get(id)
                        .map_or(Vec3::ZERO, |vertex| Vec3::from_array(vertex.position))
                }),
            }
        })
        .collect();
    (cap, surround)
}

/// Whether the cap reuses a triangle the surface already has. Winding is ignored.
pub(super) fn cap_duplicates_surface(triangles: &[[usize; 3]], taken: &TakenTriangles) -> bool {
    !taken.is_empty()
        && triangles.iter().any(|&triangle| {
            let mut triple = triangle;
            triple.sort_unstable();
            taken.contains(&triple)
        })
}

/// One triangle in the guard's world; generated ids sit past the mesh vertex
/// count, so they never collide with surface ids.
struct GuardTriangle {
    /// Used only to reject pairs sharing a vertex.
    ids: [usize; 3],
    positions: [Vec3; 3],
}

/// Whether any cap triangle pierces another or a surrounding one; shared-vertex
/// pairs are skipped.
fn cap_pierces(cap: &[GuardTriangle], surround: &[GuardTriangle]) -> bool {
    let mut pierces = false;
    piercing_pairs(cap, surround, |_, _| {
        pierces = true;
        true
    });
    pierces
}

/// Visit every piercing pair with a cap member until `visit` returns true.
/// Indices address `cap` then `surround`; pairs sharing a vertex id are skipped.
fn piercing_pairs(
    cap: &[GuardTriangle],
    surround: &[GuardTriangle],
    mut visit: impl FnMut(usize, usize) -> bool,
) {
    let cap_count = cap.len();
    let total = cap_count + surround.len();
    let triangle = |index: usize| -> &GuardTriangle {
        if index < cap_count {
            &cap[index]
        } else {
            &surround[index - cap_count]
        }
    };

    let mut bounds: Vec<(Vec3, Vec3)> = Vec::with_capacity(total);
    let mut world_lo = Vec3::splat(f32::MAX);
    let mut world_hi = Vec3::splat(f32::MIN);
    for index in 0..total {
        let [a, b, c] = triangle(index).positions;
        let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
        world_lo = world_lo.min(lo);
        world_hi = world_hi.max(hi);
        bounds.push((lo, hi));
    }

    // Sweep the widest world axis; a fixed axis degenerates on axis-aligned walls.
    let extent = world_hi - world_lo;
    let axis = if extent.x >= extent.y && extent.x >= extent.z {
        0
    } else if extent.y >= extent.z {
        1
    } else {
        2
    };
    let along = |v: Vec3| -> f32 { v.to_array()[axis] };
    let mut order: Vec<usize> = (0..total).collect();
    order.sort_unstable_by(|&lhs, &rhs| {
        along(bounds[lhs].0)
            .partial_cmp(&along(bounds[rhs].0))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(lhs.cmp(&rhs))
    });

    for (slot, &first) in order.iter().enumerate() {
        let (lo1, hi1) = bounds[first];
        for &second in order.iter().skip(slot + 1) {
            let (lo2, hi2) = bounds[second];
            if along(lo2) > along(hi1) {
                break;
            }
            if first >= cap_count && second >= cap_count {
                continue;
            }
            if lo1.x > hi2.x
                || lo2.x > hi1.x
                || lo1.y > hi2.y
                || lo2.y > hi1.y
                || lo1.z > hi2.z
                || lo2.z > hi1.z
            {
                continue;
            }
            let t1 = triangle(first);
            let t2 = triangle(second);
            if shares_vertex(t1, t2) {
                continue;
            }
            if triangles_pierce(t1, t2) && visit(first, second) {
                return;
            }
        }
    }
}

fn shares_vertex(t1: &GuardTriangle, t2: &GuardTriangle) -> bool {
    t1.ids.iter().any(|id| t2.ids.contains(id))
}

/// Any edge of one triangle passing strictly through the interior of the other.
fn triangles_pierce(t1: &GuardTriangle, t2: &GuardTriangle) -> bool {
    let a = t1.positions.map(Vec3::as_dvec3);
    let b = t2.positions.map(Vec3::as_dvec3);
    edge_pierces(a[0], a[1], &b)
        || edge_pierces(a[1], a[2], &b)
        || edge_pierces(a[2], a[0], &b)
        || edge_pierces(b[0], b[1], &a)
        || edge_pierces(b[1], b[2], &a)
        || edge_pierces(b[2], b[0], &a)
}

/// Whether `seg_start..seg_end` crosses the strict interior of `tri`.
fn edge_pierces(seg_start: DVec3, seg_end: DVec3, tri: &[DVec3; 3]) -> bool {
    let [a, b, c] = *tri;
    let normal = (b - a).cross(c - a);
    let direction = seg_end - seg_start;
    let denominator = normal.dot(direction);
    if denominator.abs() <= f64::EPSILON * normal.length() * direction.length() {
        return false; // Parallel or degenerate.
    }
    let t = normal.dot(a - seg_start) / denominator;
    if !(PIERCE_EPSILON..=1.0 - PIERCE_EPSILON).contains(&t) {
        return false;
    }
    let hit = seg_start + direction * t;
    let v0 = b - a;
    let v1 = c - a;
    let v2 = hit - a;
    let d00 = v0.dot(v0);
    let d01 = v0.dot(v1);
    let d11 = v1.dot(v1);
    let d20 = v2.dot(v0);
    let d21 = v2.dot(v1);
    let denom = d00 * d11 - d01 * d01;
    if denom <= f64::EPSILON * d00 * d11 {
        return false;
    }
    let beta = (d11 * d20 - d01 * d21) / denom;
    let gamma = (d00 * d21 - d01 * d20) / denom;
    let alpha = 1.0 - beta - gamma;
    alpha > PIERCE_EPSILON && beta > PIERCE_EPSILON && gamma > PIERCE_EPSILON
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cap_reusing_a_surface_triangle_is_detected_whatever_its_winding() {
        let taken = TakenTriangles::from([[0, 1, 2]]);
        assert!(cap_duplicates_surface(&[[2, 0, 1]], &taken));
        assert!(!cap_duplicates_surface(&[[0, 1, 3]], &taken));
        assert!(!cap_duplicates_surface(&[[2, 0, 1]], &TakenTriangles::new()));
    }

    #[test]
    fn cap_piercing_is_scale_independent() {
        for scale in [1.0e-20_f32, 1.0e-4, 1.0, 1.0e20] {
            let cap = [GuardTriangle {
                ids: [0, 1, 2],
                positions: [Vec3::ZERO, Vec3::X, Vec3::Y].map(|point| point * scale),
            }];
            let surround = [GuardTriangle {
                ids: [3, 4, 5],
                positions: [
                    Vec3::new(0.25, 0.25, -1.0),
                    Vec3::new(0.25, 0.25, 1.0),
                    Vec3::new(0.25, 1.0, 1.0),
                ]
                .map(|point| point * scale),
            }];
            assert!(
                cap_pierces(&cap, &surround),
                "cap piercing must be detected at scale {scale}"
            );
            assert!(
                cap_pierces(&surround, &cap),
                "piercing is symmetric at scale {scale}"
            );
        }
    }

    #[test]
    fn piercing_cap_triangles_reports_cap_slots_only() {
        use crate::{EditVertex, MeshTopology};

        let mesh = MeshEditBuffers {
            vertices: vec![
                EditVertex::at([0.0, 0.0, 0.0]),
                EditVertex::at([1.0, 0.0, 0.0]),
                EditVertex::at([0.0, 1.0, 0.0]),
                EditVertex::at([0.25, 0.25, -1.0]),
                EditVertex::at([0.25, 0.25, 1.0]),
                EditVertex::at([0.25, 1.0, 1.0]),
            ],
            indices: vec![3, 4, 5],
            topology: MeshTopology::TriangleMesh,
        };
        let incidence = VertexTriangleIncidence::build(&mesh);
        let ring_set: std::collections::HashSet<usize> = [3].into_iter().collect();
        let rim_positions = [Vec3::ZERO, Vec3::X, Vec3::Y];
        let candidate = CapCandidate {
            rim: &[0, 1, 2],
            rim_positions: &rim_positions,
            generated: &[],
            generated_base: 6,
            triangles: &[[0, 1, 2]],
        };
        assert_eq!(
            piercing_cap_triangles(&mesh, &incidence, &ring_set, &candidate),
            vec![0],
            "only the cap slot is reported, not the surrounding triangle"
        );
    }
}
