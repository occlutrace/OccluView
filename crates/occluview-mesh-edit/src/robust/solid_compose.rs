//! Shell union and void subtraction for robust solid parts.

use std::collections::BTreeMap;

use manifold_csg::Manifold;

use super::{RobustCsgError, invalid_input, kernel_error};
use crate::model::disjoint_set::DisjointSet;

/// Union shells that overlap with positive volume; rejects inconsistent inventories.
pub(super) fn union_overlapping_clusters(
    manifolds: &[Manifold],
    bounds: &[([f64; 3], [f64; 3])],
) -> Result<Vec<Manifold>, RobustCsgError> {
    if manifolds.is_empty() || manifolds.len() != bounds.len() {
        return Err(invalid_input("additive shell inventory is inconsistent"));
    }

    let mut clusters = DisjointSet::new(manifolds.len());
    for left in 0..manifolds.len() {
        for right in left + 1..manifolds.len() {
            if !bounds_overlap_with_positive_volume(bounds[left], bounds[right]) {
                continue;
            }
            let overlap = manifolds[left].intersection(&manifolds[right]);
            overlap.status().map_err(kernel_error)?;
            let overlap_volume = overlap.volume();
            if !overlap_volume.is_finite() {
                return Err(invalid_input("additive shell overlap volume is non-finite"));
            }
            if !overlap.is_empty() && overlap_volume > 0.0 {
                clusters.union(left, right);
            }
        }
    }

    let mut groups: BTreeMap<usize, Vec<Manifold>> = BTreeMap::new();
    for (index, manifold) in manifolds.iter().enumerate() {
        groups
            .entry(clusters.root(index))
            .or_default()
            .push(manifold.clone());
    }
    groups
        .into_values()
        .map(|group| {
            let solid = if group.len() == 1 {
                group[0].clone()
            } else {
                Manifold::batch_union(&group)
            };
            solid.status().map_err(kernel_error)?;
            Ok(solid)
        })
        .collect()
}

type Bounds = ([f64; 3], [f64; 3]);

/// Union the additive shells and subtract the voids, level by level: an additive shell inside
/// a void is an island, composed on its own so that the void does not take it away.
pub(super) fn compose_nested(
    additives: Vec<(Manifold, Bounds)>,
    voids: Vec<(usize, Manifold, Bounds)>,
) -> Result<Vec<Manifold>, RobustCsgError> {
    let mut outer = Vec::new();
    let mut islands = Vec::new();
    for (solid, bounds) in additives {
        let mut inside_a_void = false;
        for (_, void, void_bounds) in &voids {
            inside_a_void |= lies_inside(&solid, bounds, void, *void_bounds)?;
        }
        if inside_a_void {
            islands.push((solid, bounds));
        } else {
            outer.push((solid, bounds));
        }
    }
    let mut outer_voids = Vec::new();
    let mut inner_voids = Vec::new();
    for (shell_index, void, void_bounds) in voids {
        let mut inside_an_island = false;
        for (island, bounds) in &islands {
            inside_an_island |= lies_inside(&void, void_bounds, island, *bounds)?;
        }
        if inside_an_island {
            inner_voids.push((shell_index, void, void_bounds));
        } else {
            outer_voids.push((shell_index, void));
        }
    }
    let (solids, bounds): (Vec<_>, Vec<_>) = outer.into_iter().unzip();
    let mut composed =
        subtract_contained_voids(union_overlapping_clusters(&solids, &bounds)?, outer_voids)?;
    if !islands.is_empty() {
        composed.extend(compose_nested(islands, inner_voids)?);
    }
    Ok(composed)
}

fn lies_inside(
    part: &Manifold,
    part_bounds: Bounds,
    around: &Manifold,
    around_bounds: Bounds,
) -> Result<bool, RobustCsgError> {
    let boxed = (0..3).all(|axis| {
        part_bounds.0[axis] >= around_bounds.0[axis] && part_bounds.1[axis] <= around_bounds.1[axis]
    });
    if !boxed || part.volume() >= around.volume() {
        return Ok(false);
    }
    let shared = part.intersection(around);
    shared.status().map_err(kernel_error)?;
    Ok(part.volume() - shared.volume() <= part.volume() * 1.0e-8)
}

/// Subtract each inward shell from its containing additive solid.
pub(super) fn subtract_contained_voids(
    mut solids: Vec<Manifold>,
    voids: Vec<(usize, Manifold)>,
) -> Result<Vec<Manifold>, RobustCsgError> {
    for (shell_index, void) in voids {
        let container = find_void_container(shell_index, &void, &solids)?;
        let result = solids[container].difference(&void);
        result.status().map_err(kernel_error)?;
        if result.is_empty() || !result.volume().is_finite() || result.volume() <= 0.0 {
            return Err(RobustCsgError::AmbiguousShellWinding {
                shell: shell_index,
                reason: "inward shell removes its complete additive cluster".to_string(),
            });
        }
        solids[container] = result;
    }
    Ok(solids)
}

fn find_void_container(
    shell_index: usize,
    void: &Manifold,
    solids: &[Manifold],
) -> Result<usize, RobustCsgError> {
    let void_volume = void.volume();
    if !void_volume.is_finite() || void_volume <= 0.0 {
        return Err(ambiguous_void(
            shell_index,
            "inward shell has no positive volume",
        ));
    }
    let tolerance = void_volume * 1.0e-8;
    let mut container = None;
    for (index, solid) in solids.iter().enumerate() {
        let intersection = solid.intersection(void);
        intersection.status().map_err(kernel_error)?;
        let overlap = intersection.volume();
        if !overlap.is_finite() {
            return Err(ambiguous_void(
                shell_index,
                "inward shell overlap volume is non-finite",
            ));
        }
        if (void_volume - overlap).abs() <= tolerance {
            if container.replace(index).is_some() {
                return Err(ambiguous_void(
                    shell_index,
                    "inward shell has more than one additive container",
                ));
            }
        } else if !intersection.is_empty() && overlap > 0.0 {
            return Err(ambiguous_void(
                shell_index,
                "inward shell intersects an additive cluster partially",
            ));
        }
    }
    container.ok_or_else(|| {
        ambiguous_void(
            shell_index,
            "inward shell is not fully contained by an additive cluster",
        )
    })
}

fn ambiguous_void(shell: usize, reason: &str) -> RobustCsgError {
    RobustCsgError::AmbiguousShellWinding {
        shell,
        reason: reason.to_string(),
    }
}

fn bounds_overlap_with_positive_volume(
    left: ([f64; 3], [f64; 3]),
    right: ([f64; 3], [f64; 3]),
) -> bool {
    (0..3).all(|axis| left.0[axis].max(right.0[axis]) < left.1[axis].min(right.1[axis]))
}
