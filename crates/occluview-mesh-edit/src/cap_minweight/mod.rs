//! Minimum-weight cap triangulation (Barequet & Sharir 1995; Liepa 2003): a
//! dynamic program covers a cyclic 3D rim by minimising Liepa's weight,
//! `W[i][j] = best over k in (i, j) of W[i][k] + W[k][j] + weight(i, k, j)`.
//! The weight is how sharply the cover folds at its worst edge, then its area.
//! A fold is measured between two cover triangles and, at a rim edge, against
//! the scan triangle across it: area alone has no inside and outside, so a
//! cover folding back over a scan spike is not the smaller one.
//! Cost is O(n^3) time and O(n^2) memory, so rims longer than
//! [`MIN_WEIGHT_MAX_RIM`] are ear-clipped first; ties take the lowest `k`; the
//! caller rejects self-piercing covers.

mod dp;
mod ear_clip;
mod simple;

use self::dp::min_weight_triangulation;
use self::ear_clip::{clip_ears, EarRing};
pub(super) use self::simple::rim_is_simple_3d;
use super::cap_fair::RimSupport;
use super::cap_support::TakenTriangles;
use glam::{DVec3, Vec3};

/// The longest rim the minimum-weight DP covers; longer rims are ear-clipped
/// down to this size by [`clip_ears`], and one with too few ears is split into
/// sub-rims at or below this size. 512 keeps a lasso rim around one molar
/// (340-510 edges) in one piece.
pub(super) const MIN_WEIGHT_MAX_RIM: usize = 512;

/// Absolute ceiling for the hierarchical path: a socket rim of a few thousand
/// edges closes comfortably; a pathological rim past this is refused rather
/// than allocated without bound. Equal to [`crate::holes::CLOSE_HOLES_EDGE_CEILING`],
/// so the size check admits every loop the walk admits, though the pair budget in
/// `simple` can still refuse a very large rim.
pub(super) const MAX_RIM_EDGES_HIERARCHICAL: usize = crate::holes::CLOSE_HOLES_EDGE_CEILING;

/// Cover a cyclic rim of up to [`MAX_RIM_EDGES_HIERARCHICAL`] points at minimum
/// weight: whole when the DP can hold it, else after [`clip_ears`], and only a rim
/// too short of ears is split at a far, near-balanced vertex pair into sub-arcs
/// joined by a shared chord (an interior edge, watertight by construction) until
/// each leaf fits [`MIN_WEIGHT_MAX_RIM`]. `support[i]` is the scan across the edge
/// from point `i` to the next, absent where nothing folds. Returns triangles wound
/// like [`min_weight_triangulation`], or `None` for an out-of-range, degenerate or
/// uncoverable rim.
pub(super) fn min_weight_triangulation_hierarchical(
    points: &[Vec3],
    support: &[RimSupport],
    taken: &TakenTriangles,
) -> Option<Vec<[usize; 3]>> {
    let n = points.len();
    if !(3..=MAX_RIM_EDGES_HIERARCHICAL).contains(&n) {
        return None;
    }
    // The scan triangle across a rim edge lies in the plane of the edge and
    // its conormal.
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

    // What is left of the rim, in ring order, and what lies across each of
    // its edges.
    let core: Vec<usize> = (0..n).filter(|&point| ring.alive[point]).collect();
    let m = core.len();
    let points_f64: Vec<DVec3> = core.iter().map(|&point| points[point].as_dvec3()).collect();

    // Work items are arcs of the core: contiguous runs of its points in ring
    // order. The arc's two endpoints are joined by an implicit chord, so each
    // arc is the closed polygon (arc + chord) to triangulate; the first is
    // the whole core, whose chord is one of its own edges.
    let mut stack: Vec<Vec<usize>> = vec![(0..m).collect()];
    // Every split reduces the largest arc, and both children keep >= 2 edges,
    // so the arc count is bounded by m; the guard only trips on a NaN-position
    // pathology that keeps splitting without shrinking.
    let mut rounds = 0_usize;
    let round_budget = 8 * m;
    while let Some(arc) = stack.pop() {
        rounds += 1;
        if rounds > round_budget {
            return None;
        }
        let len = arc.len();
        if len < 3 {
            // A 2-point arc is just the chord; it contributes no triangle and
            // its edge cancels against the sibling. Anything shorter cannot
            // occur (splits keep >= 2 edges).
            continue;
        }
        if len <= MIN_WEIGHT_MAX_RIM {
            let sub_points: Vec<Vec3> = arc.iter().map(|&slot| points[core[slot]]).collect();
            let sub_index: Vec<usize> = arc.iter().map(|&slot| core[slot]).collect();
            // A chord of a split core has the other part's cover across it,
            // which is not known here.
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
        // arc[first..=second] and arc[second..] + arc[..=first] both keep the
        // split pair as their shared chord endpoints.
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

/// Pick a split of `arc` (positions of its original indices in `points`) into
/// two near-balanced sub-arcs at a far-apart vertex pair. Returns local slot
/// indices `(first, second)` with `first < second`, both sub-arcs keeping at
/// least two edges. Deterministic.
fn far_split_second(points: &[DVec3], arc: &[usize]) -> (usize, usize) {
    let m = arc.len();
    // Anchor at the vertex farthest from arc[0], then split the ring between
    // arc[0] and that vertex, clamped into the balanced band [m/4, 3m/4] so
    // each side keeps a healthy share and the recursion always shrinks.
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
