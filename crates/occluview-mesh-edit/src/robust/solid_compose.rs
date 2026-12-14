use std::collections::BTreeMap;

use manifold_csg::Manifold;

use super::disjoint_set::DisjointSet;
use super::{invalid_input, kernel_error, RobustCsgError};

/// Unions shells whose bounds overlap and whose intersection has positive volume; refuses an empty or mismatched inventory and a non-finite overlap volume.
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

/// Subtract each inward shell from the additive solid that fully contains it. Fails with `AmbiguousShellWinding` when containment is ambiguous or the result has no positive finite volume, and with `Kernel` on a kernel status failure.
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

/// Return the single additive solid whose overlap with `void` equals its volume within `1.0e-8 * void_volume`. Refuses non-positive or non-finite void volume, a partial overlap with any solid, and more than one full container.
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

/// True when the open boxes overlap on all three axes; boxes that only touch are false.
fn bounds_overlap_with_positive_volume(
    left: ([f64; 3], [f64; 3]),
    right: ([f64; 3], [f64; 3]),
) -> bool {
    (0..3).all(|axis| left.0[axis].max(right.0[axis]) < left.1[axis].min(right.1[axis]))
}
