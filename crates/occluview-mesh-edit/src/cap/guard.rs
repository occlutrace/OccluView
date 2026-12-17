//! Post-cap self-intersection guard: whether a candidate cap pierces itself or the nearby surface.

use std::collections::HashSet;

use glam::{DVec3, Vec3};

use super::support::{TakenTriangles, VertexTriangleIncidence};
use crate::MeshEditBuffers;

const PIERCE_EPSILON: f64 = 1e-9;

pub(crate) struct CapCandidate<'a> {
    pub(crate) rim: &'a [usize],
    pub(crate) rim_positions: &'a [Vec3],
    /// Empty for plain caps.
    pub(crate) generated: &'a [Vec3],
    pub(crate) generated_base: usize,
    pub(crate) triangles: &'a [[usize; 3]],
}

/// Whether the cap pierces itself or the surface within two rings of its rim.
pub(crate) fn candidate_pierces(
    mesh: &MeshEditBuffers,
    incidence: &VertexTriangleIncidence,
    ring_set: &HashSet<usize>,
    candidate: &CapCandidate<'_>,
) -> bool {
    let (cap, surround) = guard_triangles(mesh, incidence, ring_set, candidate);
    cap_pierces(&cap, &surround)
}

/// Piercing cap triangle indices, ascending; empty when [`candidate_pierces`] is false.
pub(crate) fn piercing_cap_triangles(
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
pub(crate) fn cap_duplicates_surface(triangles: &[[usize; 3]], taken: &TakenTriangles) -> bool {
    !taken.is_empty()
        && triangles.iter().any(|&triangle| {
            let mut triple = triangle;
            triple.sort_unstable();
            taken.contains(&triple)
        })
}

/// One triangle in the guard's world; generated ids sit past the mesh vertex count.
struct GuardTriangle {
    ids: [usize; 3],
    positions: [Vec3; 3],
}

fn cap_pierces(cap: &[GuardTriangle], surround: &[GuardTriangle]) -> bool {
    let mut pierces = false;
    piercing_pairs(cap, surround, |_, _| {
        pierces = true;
        true
    });
    pierces
}

/// Visit piercing pairs until `visit` returns true; indices address `cap` then `surround`.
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

fn edge_pierces(seg_start: DVec3, seg_end: DVec3, tri: &[DVec3; 3]) -> bool {
    let [a, b, c] = *tri;
    let normal = (b - a).cross(c - a);
    let direction = seg_end - seg_start;
    let denominator = normal.dot(direction);
    if denominator.abs() <= f64::EPSILON * normal.length() * direction.length() {
        return false;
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
mod tests;
