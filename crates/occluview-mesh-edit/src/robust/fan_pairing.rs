//! Edge-use fan pairing for shell recovery.

use glam::DVec3;

use super::disjoint_set::DisjointSet;
use super::{RobustCsgError, invalid_input};

/// Absolute tie tolerance on the summed `1 - dot` face radial cost of two pairings.
const FAN_PAIRING_TIE_TOLERANCE: f64 = 1.0e-10;
/// Maximum matched pairs per edge fan; larger fans are refused before the search.
const MAX_EDGE_FAN_PAIRS: usize = 8;

#[derive(Clone, Copy)]
pub(super) struct EdgeUse {
    pub(super) triangle: usize,
    pub(super) from: u64,
    pub(super) to: u64,
    pub(super) opposite: u64,
}

pub(super) fn pair_edge(
    components: &mut DisjointSet,
    left: EdgeUse,
    right: EdgeUse,
) -> Result<(), RobustCsgError> {
    if left.from != right.to || left.to != right.from {
        return Err(invalid_input(
            "shell winding is inconsistent across an edge",
        ));
    }
    components.union(left.triangle, right.triangle);
    Ok(())
}

fn union_pairs(components: &mut DisjointSet, pairs: &[(EdgeUse, EdgeUse)]) {
    for (left, right) in pairs {
        components.union(left.triangle, right.triangle);
    }
}

/// Pair an edge fan into shell links: unique existing-component matches, otherwise minimum
/// summed `1 - dot` of face radials; ties within `FAN_PAIRING_TIE_TOLERANCE` are errors.
pub(super) fn pair_edge_fan(
    edge: (u64, u64),
    uses: &[EdgeUse],
    positions: &[[f64; 3]],
    components: &mut DisjointSet,
) -> Result<(), RobustCsgError> {
    let (forward, reverse): (Vec<_>, Vec<_>) = uses
        .iter()
        .copied()
        .partition(|edge_use| edge_use.from == edge.0 && edge_use.to == edge.1);
    if forward.len() != reverse.len()
        || forward.is_empty()
        || forward.len() > MAX_EDGE_FAN_PAIRS
        || reverse
            .iter()
            .any(|edge_use| edge_use.from != edge.1 || edge_use.to != edge.0)
    {
        return Err(invalid_input("non-manifold edge fan is too ambiguous"));
    }
    if let Some(pairs) = pair_fan_by_existing_components(&forward, &reverse, components) {
        union_pairs(components, &pairs);
        return Ok(());
    }
    let edge_start = indexed_position(positions, edge.0)?;
    let edge_end = indexed_position(positions, edge.1)?;
    let direction = edge_end - edge_start;
    let direction_sq = direction.length_squared();
    if !direction_sq.is_finite() || direction_sq <= 0.0 {
        return Err(invalid_input("edge fan has a zero-length edge"));
    }
    let forward_radials = forward
        .iter()
        .map(|edge_use| edge_radial(*edge_use, edge_start, direction, positions))
        .collect::<Result<Vec<_>, _>>()?;
    let reverse_radials = reverse
        .iter()
        .map(|edge_use| edge_radial(*edge_use, edge_start, direction, positions))
        .collect::<Result<Vec<_>, _>>()?;
    let costs = forward_radials
        .iter()
        .map(|left| {
            reverse_radials
                .iter()
                .map(|right| 1.0 - left.dot(*right))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let mut search = FanPairSearch::new(&costs);
    search.visit(0, 0.0);
    if search.ambiguous || search.best_selection.is_empty() {
        return Err(invalid_input("non-manifold edge fan pairing is ambiguous"));
    }
    let pairs = search
        .best_selection
        .iter()
        .enumerate()
        .map(|(index, &reverse_index)| (forward[index], reverse[reverse_index]))
        .collect::<Vec<_>>();
    union_pairs(components, &pairs);
    Ok(())
}

fn pair_fan_by_existing_components(
    forward: &[EdgeUse],
    reverse: &[EdgeUse],
    components: &mut DisjointSet,
) -> Option<Vec<(EdgeUse, EdgeUse)>> {
    let reverse_roots = reverse
        .iter()
        .map(|edge_use| components.root(edge_use.triangle))
        .collect::<Vec<_>>();
    let mut used = vec![false; reverse.len()];
    let mut pairs = Vec::with_capacity(forward.len());
    for &forward_use in forward {
        let root = components.root(forward_use.triangle);
        let mut matches = reverse_roots
            .iter()
            .enumerate()
            .filter(|(index, reverse_root)| !used[*index] && **reverse_root == root);
        let (reverse_index, _) = matches.next()?;
        if matches.next().is_some() {
            return None;
        }
        used[reverse_index] = true;
        pairs.push((forward_use, reverse[reverse_index]));
    }
    used.iter().all(|is_used| *is_used).then_some(pairs)
}

fn edge_radial(
    edge_use: EdgeUse,
    edge_start: DVec3,
    edge_direction: DVec3,
    positions: &[[f64; 3]],
) -> Result<DVec3, RobustCsgError> {
    let opposite = indexed_position(positions, edge_use.opposite)?;
    let unit_edge = edge_direction.normalize();
    let radial = (opposite - edge_start) - edge_direction * 0.5;
    let radial = radial - unit_edge * radial.dot(unit_edge);
    let scale_sq = edge_direction.length_squared();
    if !radial.is_finite() || radial.length_squared() <= f64::EPSILON * scale_sq {
        return Err(invalid_input("edge fan has a degenerate adjacent face"));
    }
    Ok(radial.normalize())
}

fn indexed_position(positions: &[[f64; 3]], index: u64) -> Result<DVec3, RobustCsgError> {
    positions
        .get(
            usize::try_from(index)
                .map_err(|_| invalid_input("vertex index exceeds platform address space"))?,
        )
        .copied()
        .map(DVec3::from_array)
        .ok_or_else(|| invalid_input("vertex index is out of range"))
}

/// Exhaustive pairing search; a second pairing within the tie tolerance sets `ambiguous`.
struct FanPairSearch<'a> {
    costs: &'a [Vec<f64>],
    used: Vec<bool>,
    selection: Vec<usize>,
    best_selection: Vec<usize>,
    best_cost: f64,
    ambiguous: bool,
}

impl<'a> FanPairSearch<'a> {
    fn new(costs: &'a [Vec<f64>]) -> Self {
        Self {
            costs,
            used: vec![false; costs.len()],
            selection: Vec::with_capacity(costs.len()),
            best_selection: Vec::new(),
            best_cost: f64::INFINITY,
            ambiguous: false,
        }
    }

    fn visit(&mut self, position: usize, cost: f64) {
        if cost > self.best_cost + FAN_PAIRING_TIE_TOLERANCE {
            return;
        }
        if position == self.costs.len() {
            if cost < self.best_cost - FAN_PAIRING_TIE_TOLERANCE {
                self.best_cost = cost;
                self.best_selection.clone_from(&self.selection);
                self.ambiguous = false;
            } else if (cost - self.best_cost).abs() <= FAN_PAIRING_TIE_TOLERANCE {
                self.ambiguous = true;
            }
            return;
        }
        for reverse in 0..self.costs.len() {
            if self.used[reverse] {
                continue;
            }
            self.used[reverse] = true;
            self.selection.push(reverse);
            self.visit(position + 1, cost + self.costs[position][reverse]);
            self.selection.pop();
            self.used[reverse] = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn use_along_edge(triangle: usize, from: u64, to: u64, opposite: u64) -> EdgeUse {
        EdgeUse {
            triangle,
            from,
            to,
            opposite,
        }
    }

    #[test]
    fn symmetric_edge_fan_pairing_is_refused_as_ambiguous() {
        let positions = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.5, 1.0, 0.0],
            [0.5, 1.0, 0.0],
            [0.5, 1.0, 0.0],
            [0.5, 1.0, 0.0],
        ];
        let uses = [
            use_along_edge(0, 0, 1, 2),
            use_along_edge(1, 0, 1, 3),
            use_along_edge(2, 1, 0, 4),
            use_along_edge(3, 1, 0, 5),
        ];
        let mut components = DisjointSet::new(4);

        let error = pair_edge_fan((0, 1), &uses, &positions, &mut components)
            .expect_err("two equal-cost pairings must be refused");

        assert!(matches!(
            error,
            RobustCsgError::InvalidInput { reason }
                if reason == "non-manifold edge fan pairing is ambiguous"
        ));
    }

    #[test]
    fn same_direction_edge_uses_are_refused_as_inconsistent_winding() {
        let mut components = DisjointSet::new(2);

        let error = pair_edge(
            &mut components,
            use_along_edge(0, 0, 1, 2),
            use_along_edge(1, 0, 1, 3),
        )
        .expect_err("same-direction uses must be refused");

        assert!(matches!(
            error,
            RobustCsgError::InvalidInput { reason }
                if reason == "shell winding is inconsistent across an edge"
        ));
        assert_ne!(components.root(0), components.root(1));
    }

    #[test]
    fn unique_radial_costs_pair_each_forward_use_with_its_reverse_match() {
        let positions = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.5, 1.0, 0.0],
            [0.5, -1.0, 0.0],
            [0.5, 1.0, 0.0],
            [0.5, -1.0, 0.0],
        ];
        let uses = [
            use_along_edge(0, 0, 1, 2),
            use_along_edge(1, 0, 1, 3),
            use_along_edge(2, 1, 0, 4),
            use_along_edge(3, 1, 0, 5),
        ];
        let mut components = DisjointSet::new(4);

        pair_edge_fan((0, 1), &uses, &positions, &mut components).expect("unique radial pairing");

        assert_eq!(components.root(0), components.root(2));
        assert_eq!(components.root(1), components.root(3));
        assert_ne!(components.root(0), components.root(1));
    }

    #[test]
    fn tiny_edge_fan_pairs_by_radial_cost_without_a_scale_gate() {
        let scale = 1.0e-12_f64;
        let positions = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.5, 1.0, 0.0],
            [0.5, -1.0, 0.0],
            [0.5, 1.0, 0.0],
            [0.5, -1.0, 0.0],
        ]
        .map(|point| point.map(|value| value * scale));
        let uses = [
            use_along_edge(0, 0, 1, 2),
            use_along_edge(1, 0, 1, 3),
            use_along_edge(2, 1, 0, 4),
            use_along_edge(3, 1, 0, 5),
        ];
        let mut components = DisjointSet::new(4);

        pair_edge_fan((0, 1), &uses, &positions, &mut components)
            .expect("tiny unique radial pairing");

        assert_eq!(components.root(0), components.root(2));
        assert_eq!(components.root(1), components.root(3));
        assert_ne!(components.root(0), components.root(1));
    }
}
