//! Minimum-weight membrane cap over a cyclic rim: ear clipping trims the rim, then
//! hierarchical splits feed arcs to the dynamic program.

mod dp;
mod ear_clip;
mod rim_simplicity;

use glam::{DVec3, Vec3};

use self::dp::min_weight_triangulation;
use self::ear_clip::{EarRing, clip_ears};
pub(crate) use self::rim_simplicity::rim_is_simple_3d;
use super::fair::RimSupport;
use super::support::TakenTriangles;

const MIN_WEIGHT_MAX_RIM: usize = 512;

const MAX_RIM_EDGES_HIERARCHICAL: usize = crate::holes::CLOSE_HOLES_EDGE_CEILING;

/// Cover the closed rim `points` by ear clipping then minimum-weight arcs;
/// `support[i]` hinges edge `i -> i + 1`. Returns `None` outside the size gate, for
/// a degenerate rim, no cover avoiding `taken`, or a spent split budget.
pub(crate) fn min_weight_triangulation_hierarchical(
    points: &[Vec3],
    support: &[RimSupport],
    taken: &TakenTriangles,
) -> Option<Vec<[usize; 3]>> {
    let n = points.len();
    if !(3..=MAX_RIM_EDGES_HIERARCHICAL).contains(&n) {
        return None;
    }
    // An edge with no hinge takes the side of the rim as a whole, so a reflex corner is not
    // clipped as an ear over its neighbours. Newell normal, negated: a cap winds against it.
    let rim_side = (0..n)
        .map(|index| (points[index] - points[0]).cross(points[(index + 1) % n] - points[0]))
        .sum::<Vec3>()
        .normalize_or_zero();
    let scan: Vec<Vec3> = (0..n)
        .map(|index| {
            let conormal = support
                .get(index)
                .map_or(Vec3::ZERO, |support| support.conormal);
            let hinge = (points[(index + 1) % n] - points[index])
                .cross(conormal)
                .normalize_or_zero();
            if hinge == Vec3::ZERO {
                -rim_side
            } else {
                hinge
            }
        })
        .collect();
    let mut triangles: Vec<[usize; 3]> = Vec::with_capacity(n - 2);
    let mut ring = EarRing::new(scan);
    clip_ears(points, &mut ring, taken, MIN_WEIGHT_MAX_RIM, &mut triangles);

    let core: Vec<usize> = (0..n).filter(|&point| ring.alive[point]).collect();
    let m = core.len();
    let points_f64: Vec<DVec3> = core.iter().map(|&point| points[point].as_dvec3()).collect();

    let mut stack: Vec<Vec<usize>> = vec![(0..m).collect()];
    let mut rounds = 0_usize;
    // Each split shortens its arc; the bound only stops a pathological loop.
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
        let split = far_split_slot(&points_f64, &arc);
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

fn far_split_slot(points: &[DVec3], arc: &[usize]) -> usize {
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
    best_slot.clamp(low, high)
}

#[cfg(test)]
mod tests;
