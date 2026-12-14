//! Minimum-weight cap triangulation over a cyclic rim (Liepa 2003).
//!
//! Rings longer than `MIN_WEIGHT_MAX_RIM` are ear-clipped down to that size
//! first, as far as valid ears allow. Each remaining arc is covered by a
//! dynamic program over all its splits; an arc longer than the bound is split
//! near its middle first. The fold across a split chord is not scored, so the
//! parts are optimized independently.

mod ear_clip;
mod rim_simplicity;
mod triangulation;

use glam::{DVec3, Vec3};

use self::ear_clip::{clip_ears, EarRing};
pub(super) use self::rim_simplicity::rim_is_simple_3d;
use self::triangulation::min_weight_triangulation;
use super::cap_fair::RimSupport;
use super::cap_support::TakenTriangles;

/// Longest arc the dynamic program covers; longer rings are ear-clipped down to it.
const MIN_WEIGHT_MAX_RIM: usize = 512;

/// Largest rim the hierarchical path accepts; a longer rim returns `None`.
const MAX_RIM_EDGES_HIERARCHICAL: usize = crate::holes::CLOSE_HOLES_EDGE_CEILING;

/// Cover a rim at minimum weight.
///
/// `points` is in ring order, and `support[i]` is the scan hinge across the edge
/// from point `i` to point `i + 1`; `taken` holds sorted local triples the cover
/// may not reuse. Returns local-index triangles whose rim edges run opposite to
/// the rim, as the surrounding faces expect, or `None` when the rim is outside
/// `3..=MAX_RIM_EDGES_HIERARCHICAL` or no valid cover is found.
pub(super) fn min_weight_triangulation_hierarchical(
    points: &[Vec3],
    support: &[RimSupport],
    taken: &TakenTriangles,
) -> Option<Vec<[usize; 3]>> {
    let n = points.len();
    if !(3..=MAX_RIM_EDGES_HIERARCHICAL).contains(&n) {
        return None;
    }
    // Unit normal of the scan triangle across each rim edge; zero where support is missing.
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

    let core: Vec<usize> = (0..n).filter(|&point| ring.alive[point]).collect();
    let m = core.len();
    let points_f64: Vec<DVec3> = core.iter().map(|&point| points[point].as_dvec3()).collect();

    // Work items are contiguous arcs of the core, each closed by an implicit chord.
    let mut stack: Vec<Vec<usize>> = vec![(0..m).collect()];
    let mut rounds = 0_usize;
    // Every split shortens both parts, so the stack holds O(m) arcs; the budget
    // refuses a pathological input instead of trusting that bound.
    let round_budget = 8 * m;
    while let Some(arc) = stack.pop() {
        rounds += 1;
        if rounds > round_budget {
            return None;
        }
        let len = arc.len();
        if len < 3 {
            continue;
        }
        if len <= MIN_WEIGHT_MAX_RIM {
            let sub_points: Vec<Vec3> = arc.iter().map(|&slot| points[core[slot]]).collect();
            let sub_index: Vec<usize> = arc.iter().map(|&slot| core[slot]).collect();
            // The other part's cover is unknown at a split chord; zero treats the fold as straight.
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
        let split = split_slot(&points_f64, &arc);
        let inner: Vec<usize> = arc[..=split].to_vec();
        let mut outer: Vec<usize> = arc[split..].to_vec();
        outer.extend_from_slice(&arc[..=0]);
        stack.push(inner);
        stack.push(outer);
    }
    if triangles.len() != n - 2 {
        return None;
    }
    Some(triangles)
}

/// Split point for an arc: the point farthest from `arc[0]`, clamped to the
/// middle half of the arc so both parts shrink.
fn split_slot(points: &[DVec3], arc: &[usize]) -> usize {
    let m = arc.len();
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
    second
}

#[cfg(test)]
mod tests;
