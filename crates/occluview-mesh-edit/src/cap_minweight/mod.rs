//! Minimum-weight cap triangulation (Barequet & Sharir 1995; Liepa 2003): a DP
//! covers a cyclic 3D rim by minimising Liepa's weight,
//! `W[i][j] = best over k in (i, j) of W[i][k] + W[k][j] + weight(i, k, j)`.
//! Weight is how sharply the cover folds at its worst edge, then its area;
//! folds count against the scan triangle at rim edges, so a cover folding back
//! over a spike is not the smaller one. `O(n^3)` time and `O(n^2)` memory, so
//! long rims are ear-clipped first. The caller rejects self-piercing covers.

mod dp;
mod ear_clip;
mod simple;

use self::dp::min_weight_triangulation;
use self::ear_clip::{clip_ears, EarRing};
pub(super) use self::simple::rim_is_simple_3d;
use super::cap_fair::RimSupport;
use super::cap_support::TakenTriangles;
use glam::{DVec3, Vec3};

/// Longest rim the DP covers; longer rims are ear-clipped or split down to it.
pub(super) const MIN_WEIGHT_MAX_RIM: usize = 512;

/// Ceiling for the hierarchical path, equal to
/// [`crate::holes::CLOSE_HOLES_EDGE_CEILING`] so the size check admits every
/// loop the walk admits.
pub(super) const MAX_RIM_EDGES_HIERARCHICAL: usize = crate::holes::CLOSE_HOLES_EDGE_CEILING;

/// Cover a cyclic rim of up to [`MAX_RIM_EDGES_HIERARCHICAL`] points at minimum
/// weight: whole when the DP fits, else after [`clip_ears`] or splitting into
/// sub-arcs joined by a shared chord until each leaf fits [`MIN_WEIGHT_MAX_RIM`].
/// `support[i]` is the scan across the edge from point `i` to the next; returns
/// triangles wound like [`min_weight_triangulation`], or `None` when the rim is
/// out of range, degenerate or uncoverable.
pub(super) fn min_weight_triangulation_hierarchical(
    points: &[Vec3],
    support: &[RimSupport],
    taken: &TakenTriangles,
) -> Option<Vec<[usize; 3]>> {
    let n = points.len();
    if !(3..=MAX_RIM_EDGES_HIERARCHICAL).contains(&n) {
        return None;
    }
    // The scan triangle lies in the edge's plane and conormal.
    let scan: Vec<Vec3> = (0..n)
        .map(|index| {
            let conormal = support
                .get(index)
                .map_or(Vec3::ZERO, |support| support.conormal);
            (points[(index + 1) % n] - points[index])
                .cross(conormal)
                .normalize_or_zero()
        })
        .collect();
    let mut triangles: Vec<[usize; 3]> = Vec::with_capacity(n - 2);
    let mut ring = EarRing::new(scan);
    clip_ears(points, &mut ring, taken, MIN_WEIGHT_MAX_RIM, &mut triangles);

    // What is left of the rim, in ring order.
    let core: Vec<usize> = (0..n).filter(|&point| ring.alive[point]).collect();
    let m = core.len();
    let points_f64: Vec<DVec3> = core.iter().map(|&point| points[point].as_dvec3()).collect();

    // Work items are contiguous arcs of the core; each arc's endpoints are
    // joined by an implicit chord, so an arc is the closed polygon to cover.
    let mut stack: Vec<Vec<usize>> = vec![(0..m).collect()];
    // Each split shrinks the arc, so the budget only trips on NaN positions.
    let mut rounds = 0_usize;
    let round_budget = 8 * m;
    while let Some(arc) = stack.pop() {
        rounds += 1;
        if rounds > round_budget {
            return None;
        }
        let len = arc.len();
        if len < 3 {
            // A 2-point arc is its chord alone; shorter cannot occur.
            continue;
        }
        if len <= MIN_WEIGHT_MAX_RIM {
            let sub_points: Vec<Vec3> = arc.iter().map(|&slot| points[core[slot]]).collect();
            let sub_index: Vec<usize> = arc.iter().map(|&slot| core[slot]).collect();
            // A split chord has the other part's cover across it, unknown here.
            let sub_edges: Vec<Vec3> = (0..len)
                .map(|at| {
                    let (from, to) = (arc[at], arc[(at + 1) % len]);
                    if (from + 1) % m == to {
                        ring.across[core[from]]
                    } else {
                        Vec3::ZERO
                    }
                })
                .collect();
            let leaf = min_weight_triangulation(&sub_points, &sub_index, taken, &sub_edges)?;
            for [a, b, c] in leaf {
                triangles.push([sub_index[a], sub_index[b], sub_index[c]]);
            }
            continue;
        }
        let (first, second) = far_split_second(&points_f64, &arc);
        // Both children keep the split pair as chord endpoints.
        let inner: Vec<usize> = arc[first..=second].to_vec();
        let mut outer: Vec<usize> = arc[second..].to_vec();
        outer.extend_from_slice(&arc[..=first]);
        stack.push(inner);
        stack.push(outer);
    }
    if triangles.len() != n - 2 {
        return None;
    }
    Some(triangles)
}

/// Split `arc` into two near-balanced sub-arcs at a far-apart vertex pair.
/// Returns local slots `(first, second)`, `first < second`, each sub-arc keeping
/// at least two edges. Deterministic.
fn far_split_second(points: &[DVec3], arc: &[usize]) -> (usize, usize) {
    let m = arc.len();
    // Anchor at the vertex farthest from arc[0], clamped to a balanced band so
    // each side shrinks.
    let p0 = points[arc[0]];
    let mut best_slot = m / 2;
    let mut best_d2 = -1.0_f64;
    for (slot, &idx) in arc.iter().enumerate().skip(1) {
        let d2 = (points[idx] - p0).length_squared();
        if d2 > best_d2 {
            best_d2 = d2;
            best_slot = slot;
        }
    }
    let low = (m / 4).max(1);
    let high = (3 * m / 4).min(m - 1);
    let second = best_slot.clamp(low, high);
    (0, second)
}

#[cfg(test)]
mod tests;
